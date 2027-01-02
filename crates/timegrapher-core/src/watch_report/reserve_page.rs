//! The page of its own a report gives a Power Reserve Test (#1866): how long
//! the watch ran, its amplitude at the start and a day on, and its rate, its
//! amplitude and the temperature (#739) each hour, on the scales the app's
//! pane draws them on ([`chart_scale`]).

use super::take_page::{draw_scale, draw_times, TakePage, SCALE_W};
use super::*;
use crate::chart_scale::{step_for, HOUR_STEPS};
use crate::position_line::unit_of;
use crate::power_reserve::{chart_scale, cycle, estimate_note, pauses_text, warmth};
use crate::power_reserve::{Hour, OffSide, Results, Source};
use crate::steadiness::SeriesKind;

/// What is under the three figures at the page's head.
pub(super) struct Run {
    /// None for a run with no whole hour, which the app charts none of either.
    hours: Vec<Hour>,
    under: Vec<String>,
}

const KINDS: [SeriesKind; 2] = [SeriesKind::Rate, SeriesKind::Amplitude];

/// The page `title` heads, of the run `r` of a take with these `readings`.
pub(super) fn page(
    title: &Title,
    r: &Results,
    readings: &[Reading],
    names: PositionNames,
) -> TakePage {
    let whole = r.hours.iter().any(Hour::whole);
    let hours = if whole { r.hours.clone() } else { Vec::new() };
    let run = r.run_words();
    let (ran, run) = match run.strip_prefix("at least ") {
        Some(run) => ("Ran at least", run),
        None => ("Ran", &run[..]),
    };
    let [first, later] = heads(r);
    let figures = [
        [ran.into(), run.into(), String::new()],
        first.figure,
        later.figure,
    ];
    let position = |code| Position::parse(code).map_or_else(|| code.into(), |p| p.words_in(names));
    let positions: Vec<String> = r.position.split_whitespace().map(position).collect();
    let mut under = vec![format!(
        "{} {}",
        r.sentence(&positions.join(", ")),
        r.measured()
    )];
    under.extend(r.cycle.as_ref().map(|c: &cycle::Cycled| c.text(names)));
    under.push(hours_line(r, &hours));
    under.extend(pauses_text(r.pauses.len()));
    under.extend([first.thin, later.thin].into_iter().flatten());
    under.extend(estimate_note(&r.hours).map(String::from));
    if r.hours.iter().any(|h| h.value(SeriesKind::Rate).is_some()) {
        under.extend(clock(r, readings, names));
    }
    let averages = Averages {
        figures,
        beside_rate: None,
        under: Vec::new(),
    };
    let mut page = TakePage::new(title, averages);
    page.run = Some(Run { hours, under });
    page
}

/// An hour's amplitude at the page's head, and what is said of one read from
/// little of the hour.
struct Head {
    figure: [String; 3],
    thin: Option<String>,
}

/// The run's first hour's amplitude, and that of the hour that holds 24 h after
/// the full wind (Norm 268 on #4882), or after the first beat of a long take,
/// whose wind isn't known.
fn heads(r: &Results) -> [Head; 2] {
    let later = match r.source {
        Source::LongTake => "Amplitude, 24 h into the run",
        Source::Test => "Amplitude 24 h after winding",
    };
    let wind_h = match r.wind_s {
        s if s > 0.0 => s / 3600.0,
        _ => r.wind_h.unwrap_or(0.0),
    };
    // From the first beat, as the hours are.
    let at_h = 24.0 - wind_h;
    let day = |h: &&Hour| h.start_h() <= at_h + 1e-9 && h.start_h() + h.span_s / 3600.0 > at_h;
    let of = |name: &str, hour: Option<&Hour>, none: &str| {
        let kind = SeriesKind::Amplitude;
        let value = hour.and_then(|h| h.value(kind));
        let se = hour.and_then(|h| h.se(kind));
        let [figure, mut after] = large((value, se), HEADS[1].0, HEADS[1].1, HEADS[1].2);
        if value.is_none() {
            after = none.into();
        }
        let thin = hour.and_then(|h| h.thin(crate::confidence::Figure::Amplitude)?.long(None));
        Head {
            figure: [name.into(), figure, after],
            thin: thin.map(|why| format!("{name}: {why}")),
        }
    };
    let first = format!("Amplitude, first {}", each(&r.hours));
    let none = match at_h {
        h if h < 0.0 => "it began later",
        h if h >= r.run_s / 3600.0 => "it ran for less",
        _ => "not read",
    };
    [
        of(&first, r.hours.first(), "not read"),
        of(later, r.hours.iter().rfind(day), none),
    ]
}

/// What one of `hours` is called.
fn each(hours: &[Hour]) -> &'static str {
    match hours.iter().any(|h| h.start_s.is_some()) {
        true => "round",
        false => "hour",
    }
}

/// What a step of the charts of `hours` is, and a gap in them, or why there
/// are none.
fn hours_line(r: &Results, hours: &[Hour]) -> String {
    let each = each(&r.hours);
    if hours.is_empty() {
        let short = || format!("The run has no whole {each}, so no {each}s are drawn.");
        return r.left_out_words().map_or_else(short, String::from);
    }
    let of_several = r.hours_words().map(|w| w.replace("Each row", "Each step"));
    let mut line = of_several
        .unwrap_or_else(|| "Each step is one hour. A gap is an hour with no figure.".to_string());
    line += " Hours are counted from the first beat heard.";
    let any = |is: &dyn Fn(&Hour, SeriesKind) -> bool| {
        hours.iter().any(|h| KINDS.iter().any(|&k| is(h, k)))
    };
    if any(&|h, k| h.se(k).is_some()) {
        line += " The band along the steps is their ±.";
    }
    if any(&|h, k| h.value(k).is_some() && h.grey(k)) {
        line += &format!(" A grey step was read from only part of its {each}.");
    }
    let off = |kind| chart_scale(hours, kind, true).and_then(|s| s.off_words());
    if KINDS.into_iter().find_map(off).is_some() {
        let an = if each == "hour" { "an" } else { "a" };
        line += &format!(" A thick bar at a chart's edge is {an} {each} off its scale.");
    }
    for kind in KINDS {
        if hours.iter().all(|h| h.value(kind).is_none()) {
            line += &format!(" No {} could be read in any {each}.", kind.name());
            let why = |h: &Hour| crate::measure::no_rate(&h.caveats)?.long(None);
            let why = hours.iter().find_map(why);
            line += &why
                .filter(|_| kind == SeriesKind::Rate)
                .map_or_else(String::new, |w| format!(" {w}"));
        }
    }
    line
}

/// How the hours' rates are corrected for the sound card's clock: as the
/// take's `readings` are, unless they were read with no clock known.
fn clock(r: &Results, readings: &[Reading], names: PositionNames) -> Vec<String> {
    if r.on_card_clock() {
        return vec![UNCORRECTED.into()];
    }
    // The hours don't say which stored correction they were read with.
    let stored = readings.iter().find_map(|x| {
        let from = x.measurement.clock_applied?.from;
        matches!(
            from,
            ClockFrom::Correction | ClockFrom::LogRatedByCorrection
        )
        .then_some(from)
    });
    if let Some(from) = stored {
        let from = clock_from(from);
        return vec![format!(
            "The rate is corrected for the sound card's clock, {from}"
        )];
    }
    let of = |x: &Reading| {
        let name = x.position.words_in(names);
        (name, x.measurement.clock_applied)
    };
    clock_lines(&readings.iter().map(of).collect::<Vec<_>>())
}

pub(super) fn draw(l: &mut Layout, run: &Run) {
    let hours = &run.hours;
    for kind in KINDS {
        let Some(scale) = chart_scale(hours, kind, true) else {
            continue;
        };
        let step = |i: usize, h: &Hour| {
            Some(Step {
                value: h.value(kind)?,
                band: h.band(kind),
                off: scale.off[i],
                ink: if h.grey(kind) {
                    colour::EARLIER
                } else {
                    colour::INK
                },
            })
        };
        let chart = Chart {
            name: (kind.title(), unit_of(kind)),
            signed: kind == SeriesKind::Rate,
            axis: scale.axis,
            off: scale.off_words(),
        };
        draw_chart(l, &chart, hours, &step);
    }
    if let Some(axis) = warmth::axis(hours) {
        let step = |_: usize, h: &Hour| {
            Some(Step {
                value: h.temperature_c?,
                band: None,
                off: None,
                // No reading of the watch.
                ink: colour::SECONDARY,
            })
        };
        let chart = Chart {
            name: (warmth::CHART.0, warmth::CHART.1),
            signed: false,
            axis,
            off: None,
        };
        draw_chart(l, &chart, hours, &step);
    }
    l.y += 8.0;
    for line in &run.under {
        l.paragraph(line, SMALL);
    }
}

/// One of the charts: its name and unit, whether its figures have a sign,
/// its scale, and how many hours are off that.
struct Chart<'a> {
    name: (&'a str, &'a str),
    signed: bool,
    axis: [f64; 3],
    off: Option<String>,
}

struct Step {
    value: f64,
    band: Option<(f64, f64)>,
    off: Option<OffSide>,
    ink: u32,
}

/// How high a chart's plot is, in the page's rows: three charts and what is
/// said under them go on one page.
const PLOT_ROWS: f32 = 4.0;

/// Each of `hours` level across its own time, joined to the next where that
/// has a figure too; one off the scale is a bar along its edge.
fn draw_chart(
    l: &mut Layout,
    chart: &Chart,
    hours: &[Hour],
    step: &dyn Fn(usize, &Hour) -> Option<Step>,
) {
    let plot_h = PLOT_ROWS * l.row;
    let (name, unit) = chart.name;
    l.heading(
        &format!("{name}, each {} ({unit})", each(hours)),
        6.0 + plot_h + 24.0,
    );
    if let Some(off) = &chart.off {
        l.sheet.text_right((l.right(), l.y - 14.0), off, SMALL);
    }
    let (left, right, top) = (SIDE + SCALE_W, l.right(), l.y + 6.0);
    let foot = top + plot_h;
    let to_h = |h: &Hour| h.start_h() + h.span_s / 3600.0;
    let end = hours.iter().map(to_h).fold(0.0, f64::max);
    let x = |h: f64| left + (h / end) as f32 * (right - left);
    let [lo, hi, _] = chart.axis;
    // One off the scale runs along its edge.
    let y = |v: f64| foot - ((v.clamp(lo, hi) - lo) / (hi - lo)) as f32 * plot_h;
    let steps: Vec<_> = (hours.iter().enumerate())
        .filter_map(|(i, h)| Some((x(h.start_h()), x(to_h(h)), step(i, h)?)))
        .collect();
    for (from, to, s) in &steps {
        if let Some((low, high)) = s.band {
            let place = [*from, y(high), to - from, y(low) - y(high)];
            l.sheet.block(place, colour::LIGHT_RULE);
        }
    }
    let frame = [left, top, right, foot];
    draw_scale(l, frame, chart.axis, (chart.signed, ""));
    let apart = HOUR_STEPS.into_iter().find(|s| end / s <= 8.0);
    draw_times(l, frame, (end, apart.unwrap_or_else(|| step_for(end))), "h");
    let mut before: Option<(f32, f32)> = None;
    for (from, to, s) in &steps {
        let at = y(s.value);
        // A round's ends are sums, so they meet to within a bit.
        if let Some((_, was)) = before.filter(|b| from - b.0 < 0.01) {
            l.sheet.line((*from, was), (*from, at), 1.2, s.ink);
        }
        l.sheet.line((*from, at), (*to, at), 1.2, s.ink);
        if let Some(side) = s.off {
            let edge = if side == OffSide::Above {
                top
            } else {
                foot - 3.0
            };
            l.sheet.block([*from, edge, to - from, 3.0], s.ink);
        }
        before = Some((*to, at));
    }
    l.y = foot + 22.0;
}
