//! What a take's own page has under its results where the report asks for
//! everything (#1866): the steadiness, the isochronism and the cycles in each
//! position, as the app's panes and `timegrapher series` find them
//! ([`crate::session_doc::tested`]). It measures nothing.

use super::take_page::{draw_scale, TakePage, SCALE_W};
use super::*;
use crate::chart_scale::{axis_number, round_ends};
use crate::complication::unit_head;
use crate::figure_text::fixed_text;
use crate::joined::MIN_S;
use crate::longterm::LongConfig;
use crate::session::{timing_swing_text, Cycle, RATE_SHARE_NOTE};
use crate::session_doc::{tested, Found, Tested, Untested};
use crate::steadiness::{IsoRead, IsochronismCurve, SeriesCheck, SeriesKind};
use crate::steady_views::{curve_amp, false_alarm_level, iso_missing, iso_title};

/// What is under a take's results.
#[derive(Default)]
pub(super) struct Everything {
    positions: Vec<OfPosition>,
    /// Why there is nothing of the others, and what the tests are over.
    said: Vec<String>,
}

/// Heads the period search's cycles: a cycle the other tests found, in the
/// beat error too, is in its series' sentence.
pub(super) const SEARCHED: &str = "Cycles the period search found";

/// What was found in one position, each part under its heading.
struct OfPosition {
    steadiness: (String, Vec<SeriesCheck>),
    isochronism: Vec<(String, IsoRead)>,
    cycles: (String, Vec<Cycle>),
}

impl OfPosition {
    /// `position` none for a run the stand turned, tested whole.
    fn new(position: Option<Position>, found: Found, names: PositionNames) -> OfPosition {
        let headed = |what: &str, p: Option<Position>| match p {
            Some(p) => format!("{what} in {}", p.words_in(names)),
            None => what.into(),
        };
        let isochronism = found.isochronism.into_iter();
        let isochronism =
            isochronism.map(|(p, read)| (headed("Isochronism", p.or(position)), read));
        OfPosition {
            steadiness: (headed("Steadiness", position), found.series),
            isochronism: isochronism.collect(),
            cycles: (headed(SEARCHED, position), found.cycles),
        }
    }
}

/// `page`, of the take `s` read in `ctx`, with everything where its report
/// asks for it.
pub(super) fn with_everything(
    mut page: TakePage,
    (s, ctx): (&Session, &Ctx),
    about: &About,
) -> Result<TakePage, String> {
    if about.report.take_pages != TakePages::Everything {
        return Ok(page);
    }
    let (shown, _) = crate::session::report_states(&s.readings);
    let tested = tested(ctx, &shown)?;
    let whole = |t: &Tested| t.position.is_none() && t.found.is_ok();
    let whole = tested.iter().any(whole);
    let mut all = of(tested, about.names);
    if whole {
        let said = "The steadiness and the cycles are of every position together.";
        all.said.push(said.into());
    }
    if shown.iter().any(|r| r.complication.is_some()) && !all.positions.is_empty() {
        let said = "The steadiness, the isochronism and the cycles are of the whole test, with \
                    the complication off and on.";
        all.said.push(said.into());
    }
    page.everything = all;
    Ok(page)
}

fn of(tested: Vec<Tested>, names: PositionNames) -> Everything {
    let mut all = Everything::default();
    let (mut short, mut apart) = (Vec::new(), Vec::new());
    for t in tested {
        let name = t.position.map(|p| p.words_in(names));
        let of_it = name.unwrap_or_else(|| "the whole run".into());
        match t.found {
            Ok(found) => (all.positions).push(OfPosition::new(t.position, found, names)),
            // Down, so that none under the least reads as it.
            Err(Untested::Short) => {
                let heard = crate::library::length_text(t.heard_s.floor());
                short.push(format!("{heard} in {of_it}"));
            }
            Err(Untested::Apart) => apart.push(of_it),
        }
    }
    if !short.is_empty() {
        all.said.push(format!(
            "Steadiness, isochronism and cycles need {:.0} minutes of beats in one position. \
             Heard: {}.",
            MIN_S / 60.0,
            short.join(", ")
        ));
    }
    if !apart.is_empty() {
        all.said.push(format!(
            "No steadiness, isochronism or cycles in {}: its recordings can't be read as one.",
            apart.join(", ")
        ));
    }
    all
}

pub(super) fn draw(l: &mut Layout, all: &Everything) {
    for p in &all.positions {
        draw_steadiness(l, &p.steadiness.0, &p.steadiness.1);
        for (heading, read) in &p.isochronism {
            draw_isochronism(l, heading, read);
        }
        draw_cycles(l, &p.cycles.0, &p.cycles.1);
    }
    // What the tables' dashes and sizes are, once.
    let any = |is: fn(&Cycle) -> bool| all.positions.iter().any(|p| p.cycles.1.iter().any(is));
    let notes = [
        any(|c| c.share_percent().is_none()).then(|| RATE_SHARE_NOTE.to_string()),
        any(|c| c.size_unit == "ms").then(timing_swing_text),
    ];
    let said: Vec<&String> = notes.iter().flatten().chain(&all.said).collect();
    if !said.is_empty() {
        l.room(8.0 + LINE);
        l.y += 8.0;
    }
    for line in said {
        l.paragraph(line, SMALL);
    }
}

/// Each series' sentence, as its pane's Info has it, and its figures.
fn draw_steadiness(l: &mut Layout, heading: &str, series: &[SeriesCheck]) {
    // Each sentence whole on one page, the first with its heading.
    let high = |l: &Layout, s: &SeriesCheck| {
        LINE * l.sheet.wrapped(&s.screen_headline, l.width(), BODY).len() as f32
    };
    let first = series.first().map_or(0.0, |s| high(l, s));
    l.heading(heading, first);
    for s in series {
        l.room(high(l, s));
        l.paragraph(&s.screen_headline, BODY);
        l.y += 3.0;
    }
    let head = |k: SeriesKind| format!("{} ({})", k.title(), unit_head(k));
    let cells = |name: &str, of: &dyn Fn(&SeriesCheck) -> Option<String>| {
        let of = |s: &SeriesCheck| of(s).unwrap_or_else(|| NONE.into());
        let mut row = [name.to_string(), NONE.into(), NONE.into(), NONE.into()];
        row.iter_mut()
            .skip(1)
            .zip(series)
            .for_each(|(c, s)| *c = of(s));
        row
    };
    let step_s = series.first().map_or(0.0, |s| s.step_s);
    let rows = vec![
        cells(&format!("Readings of {step_s:.0} s"), &|s| {
            Some(s.readings.to_string())
        }),
        cells("Median", &|s| Some(true_minus(&s.series.number(s.median?)))),
        cells("Standard deviation", &|s| {
            Some(fixed_text(s.sd?, s.series.digits()))
        }),
        cells("From one reading to the next", &|s| {
            let digits = s.series.digits();
            let least = 10f64.powi(-(digits as i32));
            Some(format!(
                "± {}",
                pm_text(s.short_term_sd?.max(least), digits)?
            ))
        }),
    ];
    let of = |i: usize| series.get(i).map_or_else(String::new, |s| head(s.series));
    let [a, b, c] = [0, 1, 2].map(of);
    let table = Table {
        rows,
        left_out: Vec::new(),
    };
    l.room(14.0 + l.row * (1 + table.rows.len()) as f32);
    draw_table(l, ["", &a, &b, &c], &table);
}

/// How high the chart's plot is, in the page's rows.
const PLOT_ROWS: f32 = 5.0;

/// The rate at each amplitude, or why there is none.
fn draw_isochronism(l: &mut Layout, heading: &str, read: &IsoRead) {
    let curve = match read {
        Ok(curve) => curve,
        Err(short) => {
            l.heading(heading, 2.0 * LINE);
            l.paragraph(&iso_missing(*short), SMALL);
            return;
        }
    };
    let plot_h = PLOT_ROWS * l.row;
    l.heading(heading, LINE + 10.0 + plot_h + 26.0 + LINE);
    l.paragraph(&format!("Rate: {}", iso_title(curve)), BODY);
    l.y += 10.0;
    draw_curve(l, curve, plot_h);
    let said = format!(
        "Each square is the median rate in {:.0}° of amplitude, and its line the middle half of \
         the readings there. The rate and the amplitude are said to go together, not that one \
         moves the other.",
        curve.bin_deg
    );
    l.paragraph(&said, SMALL);
}

fn draw_curve(l: &mut Layout, curve: &IsochronismCurve, plot_h: f32) {
    let quarters = (curve.bins.iter()).flat_map(|b| [b.rate_q25, b.rate_q75]);
    let quarters: Vec<f64> = quarters.collect();
    let degrees: Vec<f64> = curve.bins.iter().map(|b| b.amplitude_deg).collect();
    let axis = position_line::value_axis(SeriesKind::Rate, &quarters);
    let (Some(axis), Some((from, to))) = (axis, curve_amp(&degrees, curve.bin_deg)) else {
        return;
    };
    let (from, to, step) = round_ends(from, to);
    let [lo, hi, _] = axis;
    // Its last figure is centred at its end.
    let (left, right, top) = (SIDE + SCALE_W, l.right() - 14.0, l.y);
    let foot = top + plot_h;
    draw_scale(l, [left, top, right, foot], axis, (true, ""));
    let x = |deg: f64| left + ((deg - from) / (to - from)) as f32 * (right - left);
    let y = |rate: f64| foot - ((rate - lo) / (hi - lo)) as f32 * plot_h;
    for i in 0..=((to - from) / step).round() as i32 {
        let deg = from + step * f64::from(i);
        let at = x(deg);
        l.sheet
            .line((at, foot), (at, foot + 4.0), 1.0, colour::RULE);
        let text = format!("{}°", axis_number(deg, step));
        l.sheet.text_centred((at, foot + 14.0), &text, SMALL);
    }
    for b in &curve.bins {
        let (x, y) = (x(b.amplitude_deg), |v| y(v));
        let (low, high) = ((x, y(b.rate_q25)), (x, y(b.rate_q75)));
        l.sheet.line(low, high, 1.2, colour::EARLIER);
        let place = [x - 2.5, y(b.rate_s_per_day) - 2.5, 5.0, 5.0];
        l.sheet.block(place, colour::INK);
    }
    l.y = foot + 26.0;
}

/// Where a cycle's size and its share end, and the room its wheel has, as
/// shares of the page's width.
const SIZE_TO: f32 = 0.44;
const SHARE_TO: f32 = 0.56;
const WHEEL_W: f32 = 0.4;

/// The period search's cycles, each with its size, its share and its wheel.
fn draw_cycles(l: &mut Layout, heading: &str, cycles: &[Cycle]) {
    // With the table's head and its first row.
    l.heading(heading, 2.0 * l.row + LINE);
    if cycles.is_empty() {
        let level = false_alarm_level(LongConfig::default().false_alarm);
        let none = format!("None in the rate or the amplitude ({level}, held across the tests).");
        l.paragraph(&none, SMALL);
        return;
    }
    let row = |l: &mut Layout, [what, size, share, wheel]: [&str; 4], style: Style| {
        let width = l.width();
        let wheel = l.sheet.wrapped(wheel, WHEEL_W * width, style);
        let height = l.row + LINE * wheel.len().saturating_sub(1) as f32;
        let y = l.y + l.row / 2.0;
        l.sheet.text((SIDE, y), what, style);
        let ends = [(SIZE_TO, size), (SHARE_TO, share)];
        for (to, text) in ends {
            l.sheet.text_right((SIDE + to * width, y), text, style);
        }
        for (i, line) in wheel.iter().enumerate() {
            let y = y + LINE * i as f32;
            l.sheet.text_right((l.right(), y), line, style);
        }
        l.y += height;
    };
    let head = ["Cycle", "Peak to peak", "Share", "Wheel"];
    row(l, head, SMALL);
    for c in cycles {
        if l.room(l.row + LINE) {
            row(l, head, SMALL);
        }
        l.rule(colour::LIGHT_RULE);
        let what = format!("{}, {} s", capital(c.series), fixed_text(c.period_s, 2));
        let share = c.share_percent();
        let share = share.map_or_else(|| NONE.into(), |p| format!("{}%", fixed_text(p, 0)));
        let wheel = true_minus(&c.wheel_text());
        row(l, [&what, &c.size_text(), &share, &wheel], BODY);
    }
    l.y += 4.0;
}
