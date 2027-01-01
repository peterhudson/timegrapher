//! The first page of a report on several takes, or on one that isn't a
//! Positions Test (#1866): a line for each, with its figures or why it has
//! none. A take's figures are its row's in Watches, with their ±.

use super::*;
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
    /// What is said of how it was read.
    said: Vec<String>,
    page: Option<take_page::TakePage>,
}

/// The title and the parts of the report on `takes`, newest first, all but
/// their photos. They are read one at a time.
pub(super) fn read(takes: &[PathBuf], about: &About) -> Result<(Title, Vec<Part>), String> {
    let mut all = Vec::new();
    for dir in takes {
        let take = crate::library::read_take(dir, 0)?;
        all.push(listed(&take, dir, about));
    }
    let common = [0, 1, 2].map(|i| {
        let mut each = all.iter().filter_map(|t| Some(&t.movement.as_ref()?[i]));
        let first = each.next()?;
        each.all(|m| m == first).then(|| first.clone()).flatten()
    });
    for t in &mut all {
        let own = t.movement.clone().unwrap_or_default();
        let own = [0, 1, 2].map(|i| own[i].clone().filter(|_| common[i].is_none()));
        if own.iter().any(Option::is_some) {
            t.line.under.insert(0, in_a_line(own));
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
    };
    let about = said_of(&all);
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
    let mut listed = Listed {
        line: Line {
            date: started(dir).map_or_else(
                || NONE.into(),
                |t| t.format("%-d %b %Y, %-I:%M %P").to_string(),
            ),
            take: name,
            figures: Err(String::new()),
            under,
        },
        movement: None,
        watch: None,
        said: Vec::new(),
        page: None,
    };
    let read = with_take(dir, about.names, |s, ctx| {
        fill(&mut listed, (take, test, dir), (s, ctx), about)
    });
    if let Err(why) = read {
        // The reason alone, where the take has nothing to read.
        let why = crate::library::measured(dir).err().unwrap_or(why);
        listed.line.figures = Err(capital(&why.replace(&format!("{}/", dir.display()), "")));
    }
    listed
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
            return Ok(());
        }
        Some(TakeTest::Complication) => {
            listed.line.figures = Err("Read with the complication off and on".into());
            listed.said.extend(s.report.test_note.clone());
            for r in &s.readings {
                let label = r.name_in(about.names);
                let said = text_report::conditions(&label, r.bph_set, &r.measurement);
                listed.said.extend(said);
            }
            return Ok(());
        }
        Some(TakeTest::Positions) => Shown::of(s, &name),
        Some(TakeTest::Poise) => {
            let all = &Position::UPRIGHT;
            Shown::over(self::shown(s).0, all, all, &name)
        }
        None => match whole(s, take, dir, &name)? {
            Ok(shown) => shown,
            Err(why) => {
                listed.line.figures = Err(why);
                return Ok(());
            }
        },
    };
    let of = [shown.of.rate, shown.of.amplitude, shown.of.beat_error];
    listed.line.figures = Ok(cells(of.map(|f| (f.mean, f.mean_se))));
    let uncorrected = shown.averages.beside_rate.map(|_| UNCORRECTED.to_string());
    listed.said.extend(shown.averages.under.iter().cloned());
    listed.said.extend(uncorrected);
    listed.said.extend(shown.about(s, &name));
    listed.said.extend(unread_lines(s, |_| true));
    if about.report.take_pages == TakePages::Results {
        let over = crate::session_doc::over_time(ctx, &s.readings)?;
        let title = Title {
            watch: watch_name(about, s.watch),
            details: vec![in_a_line(own)],
            test: dated(listed.line.take.clone(), dir),
        };
        let page = take_page::TakePage::new(&title, shown.averages).over(s, over, about.names);
        listed.page = Some(match test {
            Some(_) => page.results(&shown.table, [true; 2], about.names),
            None => page,
        });
    }
    Ok(())
}

/// The figures of a take that no test made, as its row in Watches has them
/// ([`crate::library::reading`]), or why it has none.
fn whole(
    s: &Session,
    take: &Take,
    dir: &Path,
    name: &dyn Fn(Position) -> String,
) -> Result<Result<Shown, String>, String> {
    let (position, m) = crate::library::measured(dir)?;
    let position = position.as_deref().and_then(Position::parse);
    let of_it = |r: &&Reading| position.is_none_or(|p| r.position == p);
    let Some(last) = s.readings.iter().rev().find(of_it) else {
        return Err("no reading of its last position".into());
    };
    if !m.watch_heard {
        return Ok(Err(crate::session::no_regular_beat_in(&m, last.bph_set)));
    }
    if m.no_run() {
        let why = crate::measure::no_run_text();
        return Ok(Err(format!("Beats were heard, but {why}")));
    }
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
    Ok(Ok(Shown {
        table: PositionsFigures::of(ix),
        averages: headed(headline(names, &of), under, &readings, name),
        of,
        readings,
    }))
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
fn length(s: f64) -> String {
    let m = (s / 60.0).round() as u64;
    match m {
        _ if s < 60.0 => format!("{s:.0} s"),
        0..60 => format!("{m} min"),
        _ => format!("{} h {:02} min", m / 60, m % 60),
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

/// What is said of how the takes were read, each line once: with the takes
/// it is about, unless that is all that anything is said of.
fn said_of(all: &[Listed]) -> Vec<String> {
    let dates: Vec<&str> = all.iter().map(|t| &t.line.date[..]).collect();
    let named = |i: usize| match dates.iter().filter(|d| **d == dates[i]).count() {
        1 if dates[i] != NONE => dates[i].to_string(),
        // Two that began in one minute, or one that doesn't say when.
        _ => format!("{}, {}", dates[i], all[i].line.take),
    };
    let mut lines: Vec<(&str, Vec<usize>)> = Vec::new();
    for (i, t) in all.iter().enumerate() {
        for text in &t.said {
            match lines.iter_mut().find(|l| l.0 == text) {
                Some(l) if l.1.last() == Some(&i) => {}
                Some(l) => l.1.push(i),
                None => lines.push((text, vec![i])),
            }
        }
    }
    let spoken_of = all.iter().filter(|t| !t.said.is_empty()).count();
    let whole = all.len() == 1 || spoken_of > 1;
    (lines.into_iter())
        .map(|(text, of)| match of.len() == spoken_of && whole {
            true => text.to_string(),
            false => {
                let of: Vec<String> = of.into_iter().map(named).collect();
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
        let under = if line.under.is_empty() { 0.0 } else { LINE };
        if l.room(l.row + more + under) {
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
        for text in &line.under {
            for t in l.sheet.wrapped(text, l.right() - take_x, SMALL) {
                if l.room(LINE) {
                    head(l);
                }
                l.sheet.text((take_x, l.y + LINE / 2.0 - 3.0), &t, SMALL);
                l.y += LINE;
            }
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
        under: vec![format!("Note {i}")],
    }
}
