//! The page a report gives a take of its own (#1866): its averages, its rate
//! and its amplitude through the take, and its results that aren't on the
//! first page.

use super::*;
use crate::chart_scale::{axis_number, axis_tick, step_for};
use crate::session::PositionGroup;
use crate::session_doc::{OverTime, WindowValue};
use crate::steadiness::SeriesKind;

pub(super) struct TakePage {
    /// The watch, then the test, then its movement as the first page has it,
    /// and its temperature.
    watch: String,
    test: String,
    movement: String,
    averages: Averages,
    pub(super) stretches: Vec<Stretch>,
    /// The table of positions, where the first page hasn't it, or of a
    /// Complication Test's stretches, and what heads its columns.
    pub(super) table: Option<([String; 4], Table)>,
    differences: Vec<[String; 2]>,
    /// A Power Reserve Test's, in place of all but its averages.
    pub(super) run: Option<reserve_page::Run>,
    pub(super) everything: everything_page::Everything,
}

impl TakePage {
    /// The page of the test `title` names, with no more than its averages.
    pub(super) fn new(title: &Title, averages: Averages) -> TakePage {
        TakePage {
            watch: title.watch.clone(),
            test: title.test.clone(),
            movement: with_temperature(
                title.details.first().map_or("", |d| d),
                title.temperature.as_deref(),
            ),
            averages,
            stretches: Vec::new(),
            table: None,
            differences: Vec::new(),
            run: None,
            everything: Default::default(),
        }
    }

    /// With the charts of the take `s`, whose readings are `over`, one for
    /// each. Recordings of one position with no time between them, as a take
    /// kept as a file every ten minutes has, are one stretch of it.
    pub(super) fn over(self, s: &Session, over: Vec<OverTime>, names: PositionNames) -> Self {
        // The readings shown are some of the take's, in its order.
        let (shown, _) = crate::session::report_states(&s.readings);
        let over = (s.readings.iter().zip(over))
            .filter(|(r, _)| shown.iter().any(|x| std::ptr::eq(*x, *r)));
        self.stretches(over.map(|(r, over)| (r.position.words_in(names), over)))
    }

    /// With the charts of `all`, each stretch's name and what it is read
    /// from; two of one name with no time between them are one.
    pub(super) fn stretches(mut self, all: impl Iterator<Item = (String, OverTime)>) -> Self {
        // A file begins where the one before it ended, to within this.
        const APART_S: f64 = 1.0;
        for (name, over) in all {
            match self.stretches.last_mut() {
                Some(last) if last.name == name && over.from_s - last.over.to_s < APART_S => {
                    last.over.to_s = over.to_s;
                    last.over.rate.extend(over.rate);
                    last.over.amplitude.extend(over.amplitude);
                }
                _ => self.stretches.push(Stretch { name, over }),
            }
        }
        self
    }

    /// With the results of a test of several positions, `table`: its table
    /// and its differences where the first page `hasnt` each.
    pub(super) fn results(
        mut self,
        table: &PositionsFigures,
        hasnt: [bool; 2],
        names: PositionNames,
    ) -> Self {
        let name = |p: Position| p.words_in(names);
        let ix = &table.ix;
        if hasnt[1] {
            self.differences = differences(table, &name);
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
                self.differences.push([what, format!("{rate} s/d")]);
            }
        }
        let table = || Table {
            rows: ix.positions.iter().map(|v| row(v, &name)).collect(),
            // Said on the first page.
            left_out: Vec::new(),
        };
        self.table = hasnt[0].then(|| (POSITIONS_HEAD.map(String::from), table()));
        self
    }
}

/// One position's part of the take.
pub(super) struct Stretch {
    pub(super) name: String,
    pub(super) over: OverTime,
}

pub(super) fn draw(l: &mut Layout, p: &TakePage) {
    l.bare_page();
    // Its further pages are headed as its own, not as the report.
    let again = format!("{} · {}", p.watch, p.test);
    let again = std::mem::replace(&mut l.again, again);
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
    if let Some(run) = &p.run {
        reserve_page::draw(l, run);
    }
    let drawn = [
        ("Rate over the take", SeriesKind::Rate),
        ("Amplitude over the take", SeriesKind::Amplitude),
    ]
    .map(|(heading, kind)| draw_over_time(l, heading, kind, &p.stretches));
    if drawn.contains(&true) {
        l.paragraph(
            "Each step is the rate over 10 seconds, or the amplitude over 2. A gap is where no \
             whole step could be read.",
            SMALL,
        );
    }
    if let Some((head, t)) = &p.table {
        draw_table(l, head.each_ref().map(String::as_str), t);
    }
    if !p.differences.is_empty() {
        draw_differences(l, &p.differences);
    }
    everything_page::draw(l, &p.everything);
    l.again = again;
}

/// How high a chart's plot is, in the page's rows, so it closes up as they
/// do, and the room left of it for its scale.
const PLOT_ROWS: f32 = 5.0;
pub(super) const SCALE_W: f32 = 44.0;
/// How high one line of a position's name over them is.
const NAME_LINE: f32 = 14.0;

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
    let named = all
        .iter()
        .map(|s| (x(s.over.from_s), x(s.over.to_s), &s.name[..]));
    let (named, name_h) = names_over(&l.sheet, named, l.right());
    l.heading(heading, name_h + 6.0 + plot_h + 24.0);
    for n in &named {
        for (i, line) in n.lines.iter().enumerate() {
            let y = l.y + n.top + NAME_LINE * i as f32 + NAME_LINE / 2.0;
            l.sheet.text_centred((n.middle, y), line, SMALL);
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
    let unit = if rate { "" } else { "°" };
    draw_scale(l, [left, top, right, foot], [lo, hi, step], (rate, unit));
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

/// The scale of a chart in `[left, top, right, foot]` from `lo` to `hi`: a
/// line across and its figure, with its sign and its unit, at each `step`.
pub(super) fn draw_scale(
    l: &mut Layout,
    [left, top, right, foot]: [f32; 4],
    [lo, hi, step]: [f64; 3],
    (signed, unit): (bool, &str),
) {
    for i in 0..=((hi - lo) / step).round() as i32 {
        let v = lo + step * f64::from(i);
        let at = foot - ((v - lo) / (hi - lo)) as f32 * (foot - top);
        let colour = if signed && v.abs() < step / 2.0 {
            colour::ZERO
        } else {
            colour::RULE
        };
        l.sheet.line((left, at), (right, at), 1.0, colour);
        let text = format!("{}{unit}", axis_tick(v, step, signed));
        l.sheet.text_right((left - 8.0, at), &text, SMALL);
    }
}

/// A position's name over its stretch, from `top` under the charts'
/// heading.
struct NameOver {
    middle: f32,
    top: f32,
    lines: Vec<String>,
}

/// The names of `stretches`, each from and to across the page, none past
/// `right`, and the height they take. A name has whole words, so one over a
/// short stretch is wider than it; one that would lie on another goes a
/// level up.
fn names_over<'a>(
    sheet: &Sheet,
    stretches: impl Iterator<Item = (f32, f32, &'a str)>,
    right: f32,
) -> (Vec<NameOver>, f32) {
    const APART: f32 = 6.0;
    let wide = |words: &mut dyn Iterator<Item = &str>| {
        words.map(|w| sheet.width(w, SMALL)).fold(0.0, f32::max)
    };
    // Each level's names, from and to, and how high it is; the first is
    // next to the chart.
    let mut levels: Vec<(Vec<(f32, f32)>, f32)> = Vec::new();
    let mut placed = Vec::new();
    for (from, to, name) in stretches {
        let room = wide(&mut name.split_whitespace()).max(to - from);
        let lines = sheet.wrapped(name, room, SMALL);
        let half = wide(&mut lines.iter().map(String::as_str)) / 2.0;
        let middle = ((from + to) / 2.0).min(right - half);
        let own = (middle - half, middle + half);
        let clear = |n: &(f32, f32)| n.1 + APART <= own.0 || own.1 + APART <= n.0;
        let level = (levels.iter())
            .position(|l| l.0.iter().all(clear))
            .unwrap_or(levels.len());
        if level == levels.len() {
            levels.push((Vec::new(), 0.0));
        }
        let at = &mut levels[level];
        at.0.push(own);
        at.1 = at.1.max(NAME_LINE * lines.len() as f32);
        placed.push((level, middle, lines));
    }
    let below = |level: usize| levels[..level].iter().map(|l| l.1 + APART).sum::<f32>();
    let height = (below(levels.len()) - APART).max(0.0);
    let over = |(level, middle, lines): (usize, f32, Vec<String>)| NameOver {
        middle,
        top: height - below(level) - levels[level].1,
        lines,
    };
    (placed.into_iter().map(over).collect(), height)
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
    draw_times(l, [left, foot, right, foot], (end, step_for(end)), unit);
}

/// A chart's time in `[left, top, right, foot]` from 0 to `end` of `unit`,
/// each `step` named under it and marked from `top` down.
pub(super) fn draw_times(
    l: &mut Layout,
    [left, top, right, foot]: [f32; 4],
    (end, step): (f64, f64),
    unit: &str,
) {
    for i in 0..=((end / step) + 1e-9).floor() as i32 {
        let v = step * f64::from(i);
        let x = left + (v / end) as f32 * (right - left);
        l.sheet.line((x, top), (x, foot + 4.0), 1.0, colour::RULE);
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
