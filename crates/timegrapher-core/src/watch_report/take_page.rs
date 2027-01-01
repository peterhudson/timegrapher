//! The page a report gives a take of its own (#1866): its averages, its rate
//! and its amplitude through the take, and its results that aren't on the
//! first page.

use super::*;
use crate::chart_scale::{axis_number, axis_tick, step_for};
use crate::session::PositionGroup;
use crate::session_doc::{OverTime, WindowValue};
use crate::steadiness::SeriesKind;

pub(super) struct TakePage {
    /// The watch, then the test, then its movement as the first page has it.
    watch: String,
    test: String,
    movement: String,
    averages: Averages,
    stretches: Vec<Stretch>,
    /// The table of positions, where the first page hasn't it.
    table: Option<Table>,
    differences: Vec<[String; 2]>,
}

impl TakePage {
    /// The page of the test `title` names, with no more than its averages.
    pub(super) fn new(title: &Title, averages: Averages) -> TakePage {
        TakePage {
            watch: title.watch.clone(),
            test: title.test.clone(),
            movement: title.details.first().cloned().unwrap_or_default(),
            averages,
            stretches: Vec::new(),
            table: None,
            differences: Vec::new(),
        }
    }
}

/// One position's part of the take.
struct Stretch {
    name: String,
    over: OverTime,
}

/// The page of the take `s` read, whose readings are `over`, one for each.
pub(super) fn part(s: &Session, over: Vec<OverTime>, title: &Title, about: &About) -> Part {
    let name = |p: Position| p.words_in(about.names);
    let Shown {
        table, averages, ..
    } = Shown::of(s, &name);
    // The readings shown are some of the take's, in its order.
    let (shown, _) = crate::session::report_states(&s.readings);
    let stretches = (s.readings.iter().zip(over))
        .filter(|(r, _)| shown.iter().any(|x| std::ptr::eq(*x, *r)))
        .map(|(r, over)| Stretch {
            name: name(r.position),
            over,
        })
        .collect();
    let (report, ix) = (about.report, &table.ix);
    let mut rows = Vec::new();
    if !report.differences {
        rows = differences(&table, &name);
    }
    for (group, which, rate) in [
        (PositionGroup::Horizontal, "horizontal", ix.dh_rate),
        (PositionGroup::Vertical, "vertical", ix.dv_rate),
    ] {
        // Of a test with no other positions it is the difference between all.
        let some = ix.positions.iter().any(|v| !group.holds(v.position));
        if let Some(rate) = rate.filter(|_| some) {
            let what = format!("Largest difference in rate between {which} positions");
            let rate = figure(rate, None, base_digits::RATE, false);
            rows.push([what, format!("{rate} s/d")]);
        }
    }
    Part::Take(Box::new(TakePage {
        stretches,
        table: (!report.table).then(|| Table {
            rows: ix.positions.iter().map(|v| row(v, &name)).collect(),
            // Said on the first page.
            left_out: Vec::new(),
        }),
        differences: rows,
        ..TakePage::new(title, averages)
    }))
}

pub(super) fn draw(l: &mut Layout, p: &TakePage) {
    l.bare_page();
    l.paragraph(&p.watch, SECONDARY);
    l.y += 2.0;
    let test = semibold(20.0);
    for line in l.sheet.wrapped(&p.test, l.width(), test) {
        l.sheet.text((SIDE, l.y + 12.0), &line, test);
        l.y += 25.0;
    }
    l.y += 2.0;
    l.paragraph(&p.movement, SECONDARY);
    draw_averages(l, &p.averages);
    let drawn = [
        ("Rate over the take", SeriesKind::Rate),
        ("Amplitude over the take", SeriesKind::Amplitude),
    ]
    .map(|(heading, kind)| draw_over_time(l, heading, kind, &p.stretches));
    if drawn.contains(&true) {
        l.paragraph(
            "Each step is the rate over 10 seconds, or the amplitude over 2. Nothing is drawn \
             where nothing was measured.",
            SMALL,
        );
    }
    if let Some(t) = &p.table {
        draw_table(l, t);
    }
    if !p.differences.is_empty() {
        draw_differences(l, &p.differences);
    }
}

/// How high a chart's plot is, in the page's rows, so it closes up as they
/// do, and the room left of it for its scale.
const PLOT_ROWS: f32 = 5.0;
const SCALE_W: f32 = 44.0;

/// The values of `kind` through the take, each drawn across the time it was
/// read over and joined to the next only where they touch (math-standards
/// section 15); whether there is any.
fn draw_over_time(l: &mut Layout, heading: &str, kind: SeriesKind, all: &[Stretch]) -> bool {
    let of = |s: &Stretch| match kind {
        SeriesKind::Rate => s.over.rate.clone(),
        _ => s.over.amplitude.clone(),
    };
    let lines: Vec<Vec<WindowValue>> = all.iter().map(of).collect();
    let values: Vec<f64> = lines.iter().flatten().map(|w| w.value).collect();
    let Some([lo, hi, step]) = position_line::value_axis(kind, &values) else {
        return false;
    };
    let end_s = all.iter().map(|s| s.over.to_s).fold(0.0, f64::max);
    let (left, right) = (SIDE + SCALE_W, l.right());
    let plot_h = PLOT_ROWS * l.row;
    let x = |t: f64| left + (t / end_s) as f32 * (right - left);
    let named: Vec<(f32, Vec<String>)> = (all.iter())
        .map(|s| {
            let (from, to) = (x(s.over.from_s), x(s.over.to_s));
            let lines = l.sheet.wrapped(&s.name, (to - from).max(1.0), SMALL);
            ((from + to) / 2.0, lines)
        })
        .collect();
    let name_h = 14.0 * named.iter().map(|n| n.1.len()).max().unwrap_or(0) as f32;
    l.heading(heading, name_h + 6.0 + plot_h + 24.0);
    for (middle, lines) in &named {
        for (i, line) in lines.iter().enumerate() {
            let y = l.y + 14.0 * i as f32 + 7.0;
            l.sheet.text_centred((*middle, y), line, SMALL);
        }
    }
    let top = l.y + name_h + 6.0;
    let foot = top + plot_h;
    for s in all {
        let (from, to) = (x(s.over.from_s), x(s.over.to_s));
        l.sheet
            .block([from, top, to - from, plot_h], colour::MEASURED);
    }
    let y = |v: f64| foot - ((v - lo) / (hi - lo)) as f32 * plot_h;
    let rate = kind == SeriesKind::Rate;
    for i in 0..=((hi - lo) / step).round() as i32 {
        let v = lo + step * f64::from(i);
        let (at, zero) = (y(v), rate && v.abs() < step / 2.0);
        let colour = if zero { colour::ZERO } else { colour::RULE };
        l.sheet.line((left, at), (right, at), 1.0, colour);
        let unit = if rate { "" } else { "°" };
        let text = format!("{}{unit}", axis_tick(v, step, rate));
        l.sheet.text_right((left - 8.0, at), &text, SMALL);
    }
    draw_minutes(l, (left, right, foot), end_s);
    for line in &lines {
        for run in joined(line) {
            let points = run.iter().flat_map(|w| {
                let y = y(w.value);
                [(x(w.from_s), y), (x(w.to_s), y)]
            });
            let points = thinned(&points.collect::<Vec<_>>());
            for p in points.windows(2) {
                l.sheet.line(p[0], p[1], 1.2, colour::INK);
            }
        }
    }
    l.y = foot + 26.0;
    true
}

/// The take's time under a chart that ends at `foot`, from its start to
/// `end_s`.
fn draw_minutes(l: &mut Layout, (left, right, foot): (f32, f32, f32), end_s: f64) {
    // Hours past three of them.
    let (unit_s, unit) = match end_s {
        s if s > 3.0 * 3600.0 => (3600.0, "h"),
        _ => (60.0, "min"),
    };
    let end = end_s / unit_s;
    let step = step_for(end);
    for i in 0..=((end / step) + 1e-9).floor() as i32 {
        let v = step * f64::from(i);
        let x = left + (v / end) as f32 * (right - left);
        l.sheet.line((x, foot), (x, foot + 4.0), 1.0, colour::RULE);
        let text = match i {
            0 => format!("0 {unit}"),
            _ => axis_number(v, step),
        };
        l.sheet.text_centred((x, foot + 14.0), &text, SMALL);
    }
}

/// `values` in runs that touch, each ending where the next begins.
fn joined(values: &[WindowValue]) -> impl Iterator<Item = &[WindowValue]> {
    // Windows are laid end to end on the sound's time: on a clock that
    // drifts they meet to well within this, and a cut is longer.
    const TOUCH_S: f64 = 0.01;
    values.chunk_by(|a, b| (b.from_s - a.to_s).abs() < TOUCH_S)
}

/// The line through `points`, in order across the page, with no more of them
/// than can be seen: of each column a pixel wide its first, lowest, highest
/// and last (math-standards section 15).
pub(super) fn thinned(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for column in points.chunk_by(|a, b| a.0.floor() == b.0.floor()) {
        let by = |i: &usize, j: &usize| column[*i].1.total_cmp(&column[*j].1);
        let all = || 0..column.len();
        let mut keep = vec![0, column.len() - 1];
        keep.extend(all().min_by(by));
        keep.extend(all().max_by(by));
        keep.sort_unstable();
        keep.dedup();
        out.extend(keep.into_iter().map(|i| column[i]));
    }
    out
}
