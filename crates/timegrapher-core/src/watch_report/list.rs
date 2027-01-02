//! The first page of a report on several takes, or on one that isn't a
//! Positions Test (#1866): a line for each, with its figures or why it has
//! none. A take's figures are its row's in Watches, with their ±.

use super::everything_page::with_everything;
use super::*;
use crate::figure_text::figure_minus;
use crate::library::{Take, TakeTest};

/// One take's line.
pub(super) struct Line {
    /// "16 Dec 2026, 9:25 pm".
    date: String,
    /// "Positions Test 24 h after winding", "Dial Up, 20 min".
    take: String,
    /// Rate, amplitude and beat error, or why there are none.
    figures: Result<[String; 3], String>,
    /// Under it: what it was read with where the takes differ, and its note.
    under: Vec<String>,
}

/// A take read for the list.
struct Listed {
    line: Line,
    /// Nothing for a take that can't be read.
    movement: Option<[Option<String>; 3]>,
    watch: Option<String>,
    temperature: Option<String>,
    /// What is said of how it was read.
    said: Vec<String>,
    page: Option<take_page::TakePage>,
}

impl Listed {
    fn new(
        dir: &Path,
        take: String,
        figures: Result<[String; 3], String>,
        under: Vec<String>,
    ) -> Listed {
        let date = started(dir).map(|t| t.format("%-d %b %Y, %-I:%M %P").to_string());
        Listed {
            line: Line {
                date: date.unwrap_or_else(|| NONE.into()),
                take,
                figures,
                under,
            },
            movement: None,
            watch: None,
            temperature: None,
            said: Vec::new(),
            page: None,
        }
    }
}

/// The title and the parts of the report on `takes`, newest first, all but
/// their photos. They are read one at a time.
pub(super) fn read(takes: &[PathBuf], about: &About) -> Result<(Title, Vec<Part>), String> {
    let mut all = Vec::new();
    for dir in takes {
        all.push(match crate::library::read_take(dir, 0) {
            Ok(take) => listed(&take, dir, about),
            Err(why) => Listed::new(dir, NONE.into(), Err(unread(&why, dir)), Vec::new()),
        });
    }
    let common = common(all.iter().filter_map(|t| t.movement.as_ref()));
    for t in &mut all {
        let own = in_a_line(own(t.movement.as_ref(), &common));
        let own = with_temperature(&own, t.temperature.as_deref());
        if !own.is_empty() {
            t.line.under.insert(0, own);
        }
    }
    let of_take = all.iter().find_map(|t| t.watch.as_deref());
    let mut details = vec![in_a_line(common)];
    details.retain(|d| !d.is_empty());
    details.extend(of_the_watch(about));
    let title = Title {
        watch: watch_name(about, of_take),
        details,
        test: count_and_days(takes.len(), takes.iter().filter_map(|d| started(d))),
        // Each take's line has its own.
        temperature: None,
    };
    let about = said_of(&names(&all));
    let (mut lines, mut pages) = (Vec::new(), Vec::new());
    for t in all {
        lines.push(t.line);
        pages.extend(t.page.map(|p| Part::Take(Box::new(p))));
    }
    let mut parts = vec![Part::List(lines)];
    if !about.is_empty() {
        parts.push(Part::AboutReadings(about));
    }
    parts.extend(pages);
    Ok((title, parts))
}

/// What every take of `movements` has of calibre, beat rate and lift angle.
pub(super) fn common<'a>(
    movements: impl Iterator<Item = &'a [Option<String>; 3]> + Clone,
) -> [Option<String>; 3] {
    [0, 1, 2].map(|i| {
        let mut each = movements.clone().map(|m| &m[i]);
        let first = each.next()?;
        each.all(|m| m == first).then(|| first.clone()).flatten()
    })
}

/// What a take of `movement` has of its own, beside what is `common`.
pub(super) fn own(
    movement: Option<&[Option<String>; 3]>,
    common: &[Option<String>; 3],
) -> [Option<String>; 3] {
    let of = movement.cloned().unwrap_or_default();
    [0, 1, 2].map(|i| of[i].clone().filter(|_| common[i].is_none()))
}

fn listed(take: &Take, dir: &Path, about: &About) -> Listed {
    let test = take.test(dir);
    let mut reserve = take.reserve_facts().into_iter();
    let name = match (reserve.next(), test) {
        (Some(reserve), _) => reserve,
        (None, Some(test)) => test_at(test, take.wind_h, None),
        (None, None) => positions_and_length(take, about.names),
    };
    let mut under: Vec<String> = reserve.collect();
    let note = take.notes.as_deref().map(str::trim);
    let note = note.filter(|n| about.report.take_note && !n.is_empty());
    under.extend(note.map(String::from));
    let mut listed = Listed::new(dir, name, Err(String::new()), under);
    listed.temperature = take.temperature.map(|t| t.printed());
    let read = with_take(dir, about.names, |s, ctx| {
        fill(&mut listed, (take, test, dir), (s, ctx), about)
    });
    if let Err(why) = read {
        // The reason alone, where the take has nothing to read.
        let why = crate::library::measured(dir).err().unwrap_or(why);
        listed.line.figures = Err(unread(&why, dir));
    }
    listed
}

/// `why` the take in `dir` can't be read, for the watch's owner: its first
/// line, each file of the take's in it by its name alone, without the folders
/// of this computer before it, also where its session file names it outside
/// `dir`. So too a file of the settings, as the sound cards' clocks.
pub(super) fn unread(why: &str, dir: &Path) -> String {
    let mut why = why.lines().next().unwrap_or_default().to_string();
    let m = crate::library::manifest_of(dir).unwrap_or_default();
    let named = (m.recordings.iter()).flat_map(|r| r.clock.iter().chain([&r.file]));
    // A take's sound can be named as its folder, "."; the sentence ends after.
    if let Some(text) = why.strip_suffix(&format!("{}.", dir.join(".").display())) {
        why = format!("{text}this take.");
    }
    let mut folders = vec![dir.to_path_buf()];
    folders.extend(crate::clockstore::config_dir());
    for file in named.map(|f| dir.join(f)) {
        folders.extend(file.parent().map(Path::to_path_buf));
        // One that is a folder is read file by file.
        folders.push(file);
    }
    // The longest first: one in another would leave the rest of its path.
    folders.sort_by_key(|f| std::cmp::Reverse(f.as_os_str().len()));
    for folder in folders {
        for slash in ['/', std::path::MAIN_SEPARATOR] {
            why = why.replace(&format!("{}{slash}", folder.display()), "");
        }
    }
    // A file's name is as it is on the disk.
    match why.split(' ').next() {
        Some(file) if file.contains('.') => why,
        _ => capital(&why),
    }
}

/// `listed` with what the take's session `s`, read in `ctx`, gives.
fn fill(
    listed: &mut Listed,
    (take, test, dir): (&Take, Option<TakeTest>, &Path),
    (s, ctx): (&Session, &Ctx),
    about: &About,
) -> Result<(), String> {
    let own = movement(s, &shown(s).0);
    listed.movement = Some(own.clone());
    listed.watch = s.watch.map(String::from);
    let name = |p: Position| p.words_in(about.names);
    let shown = match test {
        _ if take.is_power_reserve() => {
            listed.line.figures = Err("Read hour by hour, so no one figure".into());
            let pages = about.report.take_pages.printed();
            if let Some(run) = s.power_reserve.as_ref().filter(|_| pages) {
                let title = page_title(listed, s, own, (dir, "Power Reserve"), about);
                let page = reserve_page::page(&title, run, &s.readings, about.names);
                listed.page = Some(with_everything(page, (s, ctx), about)?);
            }
            return Ok(());
        }
        Some(TakeTest::Complication) => {
            listed.line.figures = Err("Read with the complication off and on".into());
            let note = s.report.test_note.as_deref();
            listed.said.extend(note.map(figure_minus));
            listed.said.extend(s.left_out.iter().map(|l| {
                let of = l.position.map(|p| p.label_in(about.names));
                let of = of.unwrap_or_else(|| l.file.clone());
                text_report::left_out_line(&format!("{of}, {}", l.span()), &l.why)
            }));
            for r in &s.readings {
                let label = r.name_in(about.names);
                let said = text_report::conditions(&label, r.bph_set, &r.measurement);
                listed.said.extend(said);
            }
            // As on every page with figures, of what those are from.
            let of_test = (s.readings.iter()).filter(|r| r.complication.is_some());
            listed.temperature = temperature_of(&of_test.cloned().collect::<Vec<_>>());
            let coaxial = text_report::estimate_note(&s.readings);
            listed.said.extend(coaxial.map(String::from));
            let pages = about.report.take_pages.printed();
            if let Some(results) = s.report.complication.as_ref().filter(|_| pages) {
                let title = page_title(listed, s, own, (dir, &listed.line.take), about);
                let page = complication_page::page(&title, (s, ctx), results, about.names)?;
                let all = |page| with_everything(page, (s, ctx), about);
                listed.page = page.map(all).transpose()?;
            }
            return Ok(());
        }
        Some(TakeTest::Positions) => Shown::of(s, &name),
        Some(TakeTest::Poise) => {
            let all = &Position::UPRIGHT;
            Shown::over(self::shown(s).0, all, all, &name)
        }
        None => whole(s, take, dir, &name)?,
    };
    listed.temperature = match test {
        // As on its own first page: of the readings shown.
        Some(_) => temperature_of(&shown.readings),
        // Of the position its figures are of, each time it was listed in it.
        None => {
            let last = shown.readings.first().map(|r| r.position);
            let of_last = s.readings.iter().filter(|r| Some(r.position) == last);
            temperature_of(&of_last.cloned().collect::<Vec<_>>())
        }
    };
    if let Some(why) = why_none(&shown.readings, &name) {
        listed.line.figures = Err(why);
        return Ok(());
    }
    let of = [shown.of.rate, shown.of.amplitude, shown.of.beat_error];
    listed.line.figures = match of.iter().any(|f| f.mean.is_some()) {
        true => Ok(cells(of.map(|f| (f.mean, f.mean_se)))),
        false => {
            let measured = shown.table.ix.positions.len();
            Err(capital(&mean_of_words(of[0].stops, measured, false)))
        }
    };
    listed.said.extend(shown.said(s, &name));
    if about.report.take_pages.printed() {
        let over = crate::session_doc::over_time(ctx, &s.readings)?;
        let title = page_title(listed, s, own, (dir, &listed.line.take), about);
        let page = take_page::TakePage::new(&title, shown.averages).over(s, over, about.names);
        let page = match test {
            Some(_) => page.results(&shown.table, [true; 2], about.names),
            None => page,
        };
        listed.page = Some(with_everything(page, (s, ctx), about)?);
    }
    Ok(())
}

/// The top of the own page of the take in `dir`, called `name`, of `movement`.
fn page_title(
    listed: &Listed,
    s: &Session,
    movement: [Option<String>; 3],
    (dir, name): (&Path, &str),
    about: &About,
) -> Title {
    Title {
        watch: watch_name(about, s.watch),
        details: vec![in_a_line(movement)],
        test: dated(name.into(), dir),
        temperature: listed.temperature.clone(),
    }
}

/// Why `readings` give no figure between them, each position's reason with
/// its name where they aren't all one; nothing where there is a figure. One
/// reading alone gives none with no run of beats ([`Measurement::no_run`]).
///
/// [`Measurement::no_run`]: crate::session::Measurement::no_run
fn why_none(readings: &[Reading], name: &dyn Fn(Position) -> String) -> Option<String> {
    use crate::measure::{no_run_text, waiting_text, Caveat};
    let mut all: Vec<(String, String)> = Vec::new();
    for r in readings {
        let m = &r.measurement;
        let figures = [m.rate_s_per_day, m.amplitude_deg, m.beat_error_ms];
        let short = (m.caveats.iter()).find(|c| matches!(c, Caveat::ShortSpan { .. }));
        let why = match short.and_then(|c| c.long(None)) {
            _ if !m.watch_heard => crate::session::no_regular_beat_in(m, r.bph_set),
            _ if m.no_run() && readings.len() == 1 => {
                format!("Beats were heard, but {}", no_run_text())
            }
            _ if figures.iter().any(Option::is_some) => return None,
            _ if m.awaiting => waiting_text(),
            _ if m.no_run() => format!("Beats were heard, but {}", no_run_text()),
            short => short?,
        };
        all.push((name(r.position), why));
    }
    let first = all.first()?.1.clone();
    if all.iter().all(|(_, why)| *why == first) {
        return Some(first);
    }
    let each = all
        .iter()
        .map(|(position, why)| format!("{position}: {why}"));
    Some(each.collect::<Vec<_>>().join("; "))
}

/// The figures of a take that no test made, as its row in Watches has them
/// ([`crate::library::reading`]).
fn whole(
    s: &Session,
    take: &Take,
    dir: &Path,
    name: &dyn Fn(Position) -> String,
) -> Result<Shown, String> {
    let (position, m) = crate::library::measured(dir)?;
    let position = position.as_deref().and_then(Position::parse);
    let of_it = |r: &&Reading| position.is_none_or(|p| r.position == p);
    let Some(last) = s.readings.iter().rev().find(of_it) else {
        return Err("no reading of its last position".into());
    };
    let reading = Reading {
        measurement: m,
        ..last.clone()
    };
    let figures = text_report::figures(std::slice::from_ref(&reading));
    let (_, rate, amplitude, beat_error, source, ses) = figures[0];
    let one = |mean: Option<f64>, mean_se| OverStops {
        mean,
        mean_se,
        largest_difference: None,
        stops: usize::from(mean.is_some()),
    };
    let of = ListFigures {
        rate: one(rate, ses.rate),
        amplitude: one(amplitude, ses.amplitude),
        beat_error: one(beat_error, ses.beat_error),
        beat_error_source: source,
        ..ListFigures::default()
    };
    let ix = crate::session::sourced_indices_over(None, &figures, &[reading.position]);
    let under = match take.positions.len() {
        0 | 1 => Vec::new(),
        _ => {
            let read = name(reading.position);
            vec![format!(
                "The figures are all of {read}, not of the take's other positions."
            )]
        }
    };
    let names = ["Rate", "Amplitude", "Beat Error"];
    let readings = vec![reading];
    Ok(Shown {
        table: PositionsFigures::of(ix),
        averages: headed(headline(names, &of), under, &readings, name),
        of,
        readings,
    })
}

/// "Dial Up, 20 min".
fn positions_and_length(take: &Take, names: PositionNames) -> String {
    let position = |p: &String| Position::parse(p).map_or_else(|| p.clone(), |x| x.words_in(names));
    let mut parts: Vec<String> = take.positions.iter().map(position).collect();
    if parts.is_empty() {
        parts.push("Position not given".into());
    }
    parts.extend(take.duration_s.map(length));
    parts.join(", ")
}

/// A take's length to the minute, or to the second under one.
pub(super) fn length(s: f64) -> String {
    let m = (s / 60.0).round();
    match m as u64 {
        _ if s.round() < 60.0 => format!("{s:.0} s"),
        m @ 0..60 => format!("{m} min"),
        _ => crate::power_reserve::run_text(m * 60.0),
    }
}

/// "4 takes, 16 October to 16 December 2026".
fn count_and_days(takes: usize, started: impl Iterator<Item = chrono::NaiveDateTime>) -> String {
    let count = format!("{takes} take{}", crate::measure::plural(takes));
    let days: Vec<_> = started.map(|t| t.date()).collect();
    let (Some(first), Some(last)) = (days.iter().min(), days.iter().max()) else {
        return count;
    };
    let to = last.format("%-d %B %Y").to_string();
    if first == last {
        return format!("{count}, {to}");
    }
    let from = first.format("%-d %B %Y").to_string();
    let year = last.format(" %Y").to_string();
    let from = from.strip_suffix(&year).unwrap_or(&from);
    format!("{count}, {from} to {to}")
}

/// What names each take and what is said of how it was read.
fn names(all: &[Listed]) -> Vec<(String, &[String])> {
    let dates: Vec<&str> = all.iter().map(|t| &t.line.date[..]).collect();
    let named = |i: usize| match dates.iter().filter(|d| **d == dates[i]).count() {
        1 if dates[i] != NONE => dates[i].to_string(),
        // Two that began in one minute, or one that doesn't say when.
        _ => format!("{}, {}", dates[i], all[i].line.take),
    };
    (all.iter().enumerate())
        .map(|(i, t)| (named(i), &t.said[..]))
        .collect()
}

/// What is said of how the takes `all`, each after its name, were read, each
/// line once: with the takes it is about, unless that is all that anything is
/// said of.
pub(super) fn said_of(all: &[(String, &[String])]) -> Vec<String> {
    let mut lines: Vec<(&str, Vec<usize>)> = Vec::new();
    for (i, (_, said)) in all.iter().enumerate() {
        for text in *said {
            match lines.iter_mut().find(|l| l.0 == text) {
                Some(l) if l.1.last() == Some(&i) => {}
                Some(l) => l.1.push(i),
                None => lines.push((text, vec![i])),
            }
        }
    }
    let spoken_of = all.iter().filter(|t| !t.1.is_empty()).count();
    let whole = all.len() == 1 || spoken_of > 1;
    (lines.into_iter())
        .map(|(text, of)| match of.len() == spoken_of && whole {
            true => text.to_string(),
            false => {
                let of: Vec<&str> = of.into_iter().map(|i| &all[i].0[..]).collect();
                format!("{}: {text}", of.join("; "))
            }
        })
        .collect()
}

/// What is said of the takes picked that the report is without.
pub(super) fn left_out_line(takes: usize) -> String {
    let why = "still being recorded, or its sound was being removed";
    match takes {
        1 => format!("1 take is left out: it was {why}."),
        n => format!("{n} takes are left out: each was {why}."),
    }
}

/// The heading of the photos of the take in `dir`, one of several.
pub(super) fn photos_heading(dir: &Path) -> String {
    match started(dir) {
        Some(t) => format!("Photos of the take, {}", t.format(DATE)),
        None => "Photos of the take".into(),
    }
}

/// From the page's side to the takes' names, and how wide a figure is.
const DATE_W: f32 = 165.0;
const FIGURE_W: f32 = 85.0;

pub(super) fn draw(l: &mut Layout, lines: &[Line]) {
    l.heading("Takes", 2.0 * l.row);
    let take_x = SIDE + DATE_W;
    let columns = [0.7, 0.84, 1.0].map(|share| SIDE + l.width() * share);
    let figures_x = columns[0] - FIGURE_W;
    let take_w = figures_x - take_x - 10.0;
    let head = |l: &mut Layout| {
        let y = l.y + l.row / 2.0;
        l.sheet.text((SIDE, y), "Date", SMALL);
        l.sheet.text((take_x, y), "Take", SMALL);
        let names = ["Rate (s/d)", "Amplitude", "Beat Error (ms)"];
        for (x, name) in columns.iter().zip(names) {
            l.sheet.text_right((*x, y), name, SMALL);
        }
        l.y += l.row;
    };
    head(l);
    for line in lines {
        let take = l.sheet.wrapped(&line.take, take_w, BODY);
        let why = line.figures.as_ref().err();
        let why = why.map_or_else(Vec::new, |w| {
            l.sheet.wrapped(w, l.right() - figures_x, SECONDARY)
        });
        let more = take.len().max(why.len()).saturating_sub(1) as f32 * LINE;
        let under = (line.under.iter())
            .flat_map(|t| l.sheet.wrapped(t, l.right() - take_x, SMALL))
            .collect::<Vec<_>>();
        // A take and the first lines under it are on one page.
        let first = under.len().min(4) as f32 * LINE;
        if l.room(l.row + more + first) {
            head(l);
        }
        l.rule(colour::LIGHT_RULE);
        let y = l.y + l.row / 2.0;
        l.sheet.text((SIDE, y), &line.date, BODY);
        for (i, t) in take.iter().enumerate() {
            l.sheet.text((take_x, y + LINE * i as f32), t, BODY);
        }
        for (i, t) in why.iter().enumerate() {
            l.sheet.text((figures_x, y + LINE * i as f32), t, SECONDARY);
        }
        for (x, t) in columns.iter().zip(line.figures.iter().flatten()) {
            l.sheet.text_right((*x, y), t, BODY);
        }
        l.y += l.row + more;
        for t in &under {
            if l.room(LINE) {
                head(l);
            }
            l.sheet.text((take_x, l.y + LINE / 2.0 - 3.0), t, SMALL);
            l.y += LINE;
        }
    }
}

/// A made-up line, for a list of as many as a test wants.
#[cfg(test)]
pub(super) fn line(i: usize) -> Line {
    Line {
        date: format!("{i}"),
        take: format!("Take {i}"),
        figures: match i % 3 {
            0 => Err(format!(
                "Why {i} has none, in more words than one line holds here"
            )),
            _ => Ok(["+1.0 ± 0.2", "280° ± 3°", "0.10 ± 0.01"].map(String::from)),
        },
        under: ["Lift", "Note"].map(|t| format!("{t} {i}")).to_vec(),
    }
}
