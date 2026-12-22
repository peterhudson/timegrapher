//! The Power Reserve Test: the watch wound fully, set on the stand in one
//! position, and listened to until it stops. The app finds the stop
//! (core [`power_reserve`]: the last beat heard before ten minutes with
//! none), keeps the take in the watch's history with the run's results
//! beside it in `power-reserve.json`, and shows the run time. No verdict
//! is given.
//!
//! While it runs the computer is kept awake, the sound is kept, and the
//! position can't change and the listening can't pause: a run is one
//! position from wind to stop.

use crate::app::Position;
use crate::hour_steps;
use crate::theme;
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use timegrapher_core::be_angle;
use timegrapher_core::beats::Beat;
use timegrapher_core::confidence::Figure;
use timegrapher_core::csv;
use timegrapher_core::figure_text::{base_digits, figure, fixed_text, true_minus};
use timegrapher_core::library::length_text;
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::power_reserve::{self, Ending, Heard, Results};
use timegrapher_core::recorder::STORED_BITS;
use timegrapher_core::session::{beat_error_source_label, BeatErrorSource};
use timegrapher_core::steadiness::SeriesKind;

/// Bytes of sound written an hour at `sample_rate`, one channel, as the
/// recorder keeps it: at [`STORED_BITS`] whatever the microphone gives.
pub fn bytes_per_hour(sample_rate: u32) -> u64 {
    u64::from(sample_rate) * u64::from(STORED_BITS.div_ceil(8)) * 3600
}

/// The sound a run of [`power_reserve::LIMIT_S`] could write at most.
pub fn bytes_needed(sample_rate: u32) -> u64 {
    bytes_per_hour(sample_rate) * (power_reserve::LIMIT_S / 3600.0) as u64
}

/// Bytes free to this user on the disk holding `dir` (core's one source).
pub use timegrapher_core::library::free_bytes;

/// A size in GB, one decimal: "17.3 GB".
pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// Beats a run keeps, from its first to its limit at 43,200 bph, the
/// fastest beat rate, so its start and its hours are read from every beat
/// of it, not only the day the Bench keeps (about 80 MB at most).
pub const RUN_BEATS_KEPT: usize =
    (power_reserve::LIMIT_S as usize + power_reserve::STOP_AFTER_S as usize) * 12;

/// Where a cycled run's watch is after a turn that failed part way: in
/// no position the cycle names (Hugh 167 on #3114).
const CYCLE_LOST: &str = "no named position, where the stand stopped turning it";

/// A test under way or finished.
#[derive(Debug, Clone)]
pub struct Test {
    pub position: Position,
    /// Keep the sound in the take, or keep its analysis only.
    pub keep_sound: bool,
    /// When it started, UTC, RFC 3339.
    pub started_utc: String,
    /// The session's audio seconds when it started: beats before don't
    /// count.
    pub began_s: f64,
    /// The beats heard since.
    pub heard: Heard,
    /// Reads the beats since it began, each only once (#1892).
    hearing: power_reserve::Hearing,
    /// Picks the one rate it reads at ([`Test::bph`], #2496).
    rate: power_reserve::TestRate,
    /// The session's audio seconds when last looked at.
    pub now_s: f64,
    /// How it ended, once it has.
    pub ending: Option<Ending>,
    /// Its results, once it has ended and the stop was found.
    pub results: Option<Results>,
    /// While it runs, its hours so far, the newest still filling.
    pub so_far: Vec<power_reserve::Hour>,
    /// How many of those hours no later round can change, for a run
    /// turned through several positions
    /// ([`power_reserve::rounds::Rounds::settled`]).
    pub settled: Option<u32>,
    /// The take it was saved as.
    pub saved: Option<PathBuf>,
    /// Its take is being written.
    pub saving: bool,
    /// Its results not yet written into its take after its recording
    /// failed (the disk full, say): the take, and when the write last
    /// failed, tried again a minute later (#1380).
    pub unwritten: Option<(PathBuf, std::time::Instant)>,
    /// The beat rate it reads at, as [`power_reserve::TestRate::hold`]
    /// holds it from the session's locks ([`Test::hold_bph`]): its stop
    /// and hours are read at it after an automatic rate lets go (#1394)
    /// or locks on noise (#1617, #2496).
    pub bph: Option<u32>,
    /// Its take's hours since full wind at its start, fixed when it
    /// began: a stop found later lets the watch's wind go, never the
    /// take's (#2001).
    pub wind_h: Option<f64>,
    /// A plan Cycle's true seconds from the plan's wind to its first beat,
    /// once that beat is heard, so the run so far counts from the wind
    /// as its results will ([`power_reserve::reserve_s`], #3272). 0
    /// outside a plan.
    pub wind_s: f64,
    /// A run the station's stand turns through several positions (#3062,
    /// pick 2A): the cycle and where it has been, kept into its results
    /// as it ends ([`power_reserve::cycle`]). None for a run in one
    /// position.
    pub cycle: Option<power_reserve::cycle::Cycle>,
    /// A cycled run waiting for the stand to turn the watch to its first
    /// position, where the run begins: that position.
    pub first_turn: Option<Position>,
    /// The positions this run turns through, as it began: the pane's
    /// menu or a plan step's own. What the greyed menu shows while it
    /// runs (#3282).
    pub positions: Option<timegrapher_core::plan::RunDownPositions>,
}

impl Test {
    pub fn new(position: Position, keep_sound: bool, started_utc: String, began_s: f64) -> Test {
        Test {
            position,
            keep_sound,
            started_utc,
            began_s,
            heard: power_reserve::heard(&[], 1.0),
            hearing: power_reserve::Hearing::default(),
            rate: power_reserve::TestRate::default(),
            now_s: began_s,
            ending: None,
            results: None,
            so_far: Vec::new(),
            settled: None,
            saved: None,
            saving: false,
            unwritten: None,
            bph: None,
            wind_h: None,
            wind_s: 0.0,
            cycle: None,
            first_turn: None,
            positions: None,
        }
    }

    pub fn running(&self) -> bool {
        self.ending.is_none()
    }

    /// Read the session's `beats` up to `now_s` at `beat_s` seconds a
    /// beat: how it ended, when it just has (the watch stopped, or the
    /// time limit).
    pub fn update(&mut self, beats: &[Beat], beat_s: f64, now_s: f64) -> Option<Ending> {
        if !self.running() {
            return None;
        }
        let from = beats.partition_point(|b| b.time < self.began_s);
        self.heard = self.hearing.update(&beats[from..], beat_s);
        self.now_s = now_s;
        let ending = self.heard.ending(now_s, self.began_s)?;
        self.ending = Some(ending);
        Some(ending)
    }

    /// The rate it reads at ([`Test::bph`]), with the session's `beats`
    /// heard so far and its lock now `lock`.
    pub fn hold_bph(&mut self, beats: &[Beat], lock: Option<u32>) -> Option<u32> {
        let from = beats.partition_point(|b| b.time < self.began_s);
        self.rate.hold(&mut self.bph, lock, &beats[from..]).0
    }

    /// End it by hand.
    pub fn stop(&mut self) {
        if self.running() {
            self.ending = Some(Ending::ByHand);
        }
    }

    /// Its results, with `to_true` mapping audio seconds to true seconds:
    /// `None` until it ends, or when no beat was heard. Its ending is
    /// checked against its run by the rule every surface writes a test's
    /// results with ([`power_reserve::confirmed`], #2502).
    pub fn finish(&mut self, to_true: impl Fn(f64) -> f64) -> Option<&Results> {
        let ending = power_reserve::confirmed(self.ending?, &self.heard, self.now_s);
        self.ending = Some(ending);
        self.results = Results::of(
            &self.heard,
            ending,
            &self.started_utc,
            self.position.code(),
            self.keep_sound,
            to_true,
        );
        // A cycled run names every position it was in, each pause's and
        // the stop's (core's record).
        if let (Some(c), Some(r)) = (&self.cycle, self.results.as_mut()) {
            c.keep(r);
        }
        self.results.as_ref()
    }

    /// How many of its hours so far are kept, the rest measured again:
    /// those settled, or in one position the whole ones.
    pub fn settled_hours(&self) -> u32 {
        let whole = || self.so_far.iter().take_while(|h| h.whole()).count() as u32;
        self.settled.unwrap_or_else(whole)
    }

    /// How many positions each of its hours is the mean of; none for a
    /// run in one position.
    fn mean_over(&self) -> Option<usize> {
        match &self.results {
            Some(r) => r.mean_over(),
            None => self.cycle.as_ref()?.several(),
        }
    }

    /// Seconds from the first beat heard to now, or to the last beat once
    /// ended, in audio seconds.
    pub fn run_so_far_s(&self) -> f64 {
        match (self.heard.first_s, self.heard.last_s) {
            (Some(a), Some(b)) if !self.running() => b - a,
            (Some(a), _) => (self.now_s - a).max(0.0),
            _ => 0.0,
        }
    }
}

/// The Power Reserve pane: before a run, one line of what to do; then
/// the run in a title line (#1528), a grey chip when it is read from a
/// long take, and the hour charts and table, which take the rest of the
/// pane and scroll in it, with the Info panel ("i") beside them when
/// `info`. `card` is the position card's title as drawn, `watch` the
/// watch the take is kept in (none: Unsorted), and `ready` whether a run
/// is set up, waiting for Start Test on the Listen card.
#[cfg(test)]
pub fn pane(
    ui: &mut egui::Ui,
    test: Option<&Test>,
    free: Option<(u64, u64)>,
    (card, watch): (&str, &str),
    ready: bool,
    (info, shown): (bool, [bool; 3]),
) {
    let set_up = set_up_words(card, None);
    pane_first(ui, test, free, watch, (ready, &set_up), (info, shown));
}

/// [`pane`], `set_up` the line before a run: [`set_up_words`], or why the
/// run set up can't start.
pub fn pane_first(
    ui: &mut egui::Ui,
    test: Option<&Test>,
    free: Option<(u64, u64)>,
    watch: &str,
    (ready, set_up): (bool, &str),
    (info, shown): (bool, [bool; 3]),
) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let Some(t) = test else {
        before_line(ui, free, set_up, ready);
        return;
    };
    let pal = theme::pal(ui);
    // One line, its height fixed, so nothing under it moves as it changes.
    let line = run_title(t);
    ui.add(egui::Label::new(theme::caption(&line).color(pal.text)).truncate());
    if let Some(chip) = t.results.as_ref().and_then(|r| r.source.chip()) {
        let full = t.results.as_ref().and_then(|r| r.source.text());
        let why: Vec<String> = full.map(|w| format!("{w}.")).into_iter().collect();
        theme::chip(ui, chip, chip, &why, ui.available_width());
    }
    let hours: &[power_reserve::Hour] = if t.running() {
        &t.so_far
    } else {
        t.results.as_ref().map_or(&[], |r| &r.hours)
    };
    theme::with_info(
        ui,
        info,
        egui::Id::new("reserve info"),
        // In the position names chosen (#1994).
        |ui, h| {
            let names = crate::app::position::names(ui.ctx());
            let lines: Vec<String> = info_lines_in(t, watch, hours, names)
                .iter()
                .map(|l| names.rename(l))
                .collect();
            info_panel(ui, &lines, h)
        },
        |ui| {
            if !hours.is_empty() {
                hour_area(ui, hours, t.running(), shown, None);
            } else if t.results.as_ref().is_some_and(Results::hours_left_out) {
                let words = RichText::new(power_reserve::rounds::OLD_HOURS);
                ui.add(egui::Label::new(words.color(pal.text_secondary)).wrap());
            }
        },
    );
}

/// The pane on a plan run's takes read as one run-down (#3272, Hugh
/// 199): its caption from core (or, while it is read, core's reading
/// line alone), then each take's hours placed at their hours since the
/// wind, the gaps between takes left as gaps.
pub fn run_down_pane(
    ui: &mut egui::Ui,
    caption: &str,
    hours: &[power_reserve::Hour],
    placed: Option<&Placed>,
    shown: [bool; 3],
) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let pal = theme::pal(ui);
    ui.add(egui::Label::new(theme::caption(caption).color(pal.text)).truncate());
    if let (false, Some(placed)) = (hours.is_empty(), placed) {
        hour_area(ui, hours, false, shown, Some(placed));
    }
}

/// The run's title line (#1528): while it runs, the run so far and how
/// the beats stand ("4 h 12 min · Running"); once it ends, core's
/// [`power_reserve::title`] ("Ran 9 h 46 min · No beat heard"). Either
/// says what the hours under it are the mean of
/// ([`power_reserve::rounds::titled`], #3430).
pub(crate) fn run_title(t: &Test) -> String {
    let hours = t.results.as_ref().map_or(&t.so_far, |r| &r.hours);
    let over = t.mean_over().filter(|_| !hours.is_empty());
    power_reserve::rounds::titled(run_words(t), over)
}

fn run_words(t: &Test) -> String {
    let restarts = t.heard.pauses.len();
    if t.running() {
        let state = match t.heard.silent_s(t.now_s) {
            None => "Waiting for the first beats".to_string(),
            Some(s) if s >= power_reserve::PAUSE_S => format!("No beat for {}", length_text(s)),
            Some(_) => "Running".to_string(),
        };
        let mut line = format!(
            "{} \u{b7} {state}",
            power_reserve::run_text(power_reserve::reserve_s(t.wind_s, t.run_so_far_s()))
        );
        if restarts > 0 {
            line += &format!(" \u{b7} {}", power_reserve::restarted_text(restarts));
        }
        return line;
    }
    match t.results.as_ref() {
        Some(r) => power_reserve::title(r.reserve_s(), r.ending, r.source, restarts),
        None => {
            let ending = t.ending.unwrap_or(power_reserve::Ending::ByHand);
            power_reserve::title(
                power_reserve::reserve_s(t.wind_s, t.run_so_far_s()),
                ending,
                power_reserve::Source::Test,
                restarts,
            )
        }
    }
}

/// The Info panel's paragraphs, in Hugh's order (#1528): the run in
/// full, where its take is kept, the beats' pauses, then what the grey
/// cells mean. `hours` are those the pane shows.
#[cfg(test)]
fn info_lines(t: &Test, watch: &str, hours: &[power_reserve::Hour]) -> Vec<String> {
    info_lines_in(t, watch, hours, PositionNames::Crown)
}

/// [`info_lines`], a cycled run's positions in `names`.
pub(crate) fn info_lines_in(
    t: &Test,
    watch: &str,
    hours: &[power_reserve::Hour],
    names: PositionNames,
) -> Vec<String> {
    let mut lines = Vec::new();
    // A cycled run: the position the stand holds now, and once ended
    // every position it was in.
    let position = match (&t.cycle, &t.results) {
        // Ended or opened: the record's cycle, as an opened run has no
        // live one (Vernon 274 on #3114).
        (_, Some(r)) if !t.running() && r.cycle.is_some() => {
            power_reserve::cycle::codes_in(&r.position, names)
        }
        (Some(c), _) => c
            .here()
            .and_then(Position::from_name)
            .map_or_else(|| CYCLE_LOST.to_string(), |p| p.label_in(names).to_string()),
        _ => t.position.label_in(names).to_string(),
    };
    let position = position.as_str();
    if let (true, Some(first)) = (t.running(), t.first_turn) {
        lines.push(format!(
            "Waiting for the stand to turn the watch to {}: the run begins there.",
            first.label_in(names)
        ));
    } else if t.running() {
        let mut run = power_reserve::measured_so_far(t.wind_s).to_string();
        if t.heard
            .silent_s(t.now_s)
            .is_some_and(|s| s >= power_reserve::PAUSE_S)
        {
            run += &format!(
                " The run ends after {} min with no beat.",
                power_reserve::STOP_AFTER_S / 60.0
            );
        }
        lines.push(format!("Running in {position}. {run}"));
        if let Some(c) = &t.cycle {
            lines.push(c.text(names));
        }
    } else {
        let sentence = t.results.as_ref().map_or_else(
            || {
                let ending = t.ending.unwrap_or(power_reserve::Ending::ByHand);
                power_reserve::sentence(
                    t.run_so_far_s(),
                    ending,
                    power_reserve::Source::Test,
                    position,
                    None,
                )
            },
            |r| r.sentence(position),
        );
        let measured = (t.results.as_ref()).map_or(power_reserve::RUN_MEASURED, |r| r.measured());
        lines.push(format!("{sentence} {measured}"));
        if let Some(c) = t.results.as_ref().and_then(|r| r.cycle.as_ref()) {
            lines.push(c.text(names));
        }
    }
    // What its hours are, where they are of several positions.
    lines.extend(match (&t.results, t.mean_over()) {
        (Some(r), _) => r.hours_words(),
        (None, Some(k)) => Some(power_reserve::rounds::hours_words(k)),
        (None, None) => None,
    });
    if t.saving {
        lines.push("Saving the take\u{2026}".to_string());
    } else if let Some(p) = &t.saved {
        let place = if watch.is_empty() { "Unsorted" } else { watch };
        let name = p
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into());
        // Read only while the panel shows: whether the sound is gone yet.
        let alone = (!t.keep_sound).then(|| timegrapher_core::analysis_take::is_analysis_only(p));
        lines.push(format!("Kept in {place}. {}.", kept_words(&name, alone)));
    }
    let n = t.heard.pauses.len();
    if n > 0 {
        lines.push(format!(
            "Beats stopped and came back {n} time{} on the way. {}.",
            timegrapher_core::measure::plural(n),
            pause_hint()
        ));
    }
    lines.extend(hour_key_text(hours));
    lines
}

/// What the beats' pauses are.
fn pause_hint() -> String {
    format!(
        "Silences of {:.0} s or more inside the run, after which the beats came back: a watch \
         near the end can stop and start again with a knock",
        power_reserve::PAUSE_S
    )
}

/// The Info panel: its paragraphs under "Run", as [`theme::info_text`]
/// draws them.
fn info_panel(ui: &mut egui::Ui, lines: &[String], max_h: f32) {
    let id = egui::Id::new("reserve info panel");
    theme::info_text(ui, id, ("Run", lines), max_h);
}

/// What to do before a run: set the position on the card `card`, or, with
/// a stand turning the watch, where it turns it to first (Walter 203 on
/// #3114).
pub(crate) fn set_up_words(card: &str, first: Option<&str>) -> String {
    match first {
        Some(p) => format!(
            "Wind fully, then press Start Test: the stand turns the watch to {p} first, and \
             the run begins there."
        ),
        None => format!("Wind fully, set the position on the {card} card, then press Start Test."),
    }
}

/// Before a run: what to do, whole and wrapping, with a warning when the
/// disk where the take is kept has too little room for a long run. Its
/// room is the taller of its two forms at the pane's width, so the
/// warning under it stays put as the words change (#2965).
fn before_line(ui: &mut egui::Ui, free: Option<(u64, u64)>, set_up: &str, ready: bool) {
    let pal = theme::pal(ui);
    let set_up = set_up.to_string();
    let not_yet = "New Test sets a run up on a clear Bench.".to_string();
    let w = ui.available_width();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let tall = |t: &str| {
        ui.fonts_mut(|f| f.layout(t.to_string(), font.clone(), pal.text_secondary, w))
            .size()
            .y
    };
    let h = tall(&set_up).max(tall(&not_yet));
    let words = if ready { set_up } else { not_yet };
    let mut line = ui
        .allocate_ui_with_layout(
            egui::vec2(w, h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(egui::vec2(w, h));
                ui.add(egui::Label::new(RichText::new(words).color(pal.text_secondary)).wrap())
            },
        )
        .inner;
    if let Some((have, need)) = free {
        let room = format!(
            "{} free where the take is kept; a run of up to {} writes up to {} of sound.",
            gb(have),
            timegrapher_core::power_reserve::limit_text(),
            gb(need)
        );
        if have >= need {
            line = line.on_hover_text(room);
        } else {
            theme::alert_label(
                ui,
                theme::Alert::Warning,
                &format!(
                    "Only {} free where the take is kept: a long run could fill the disk.",
                    gb(have)
                ),
                true,
            )
            .on_hover_text(room);
        }
    }
    let _ = line;
}

/// Where the run's take is kept, named `name`, for the run line's hover:
/// `alone` is none with its sound kept, else whether its beats and
/// readings are saved and the sound deleted yet (Hugh's wording, 11-04).
fn kept_words(name: &str, alone: Option<bool>) -> String {
    match alone {
        None => format!("Kept as \"{name}\". Every pane reads it like any other take"),
        Some(false) => format!(
            "Kept as \"{name}\". Saving its beats and readings; the sound is deleted when \
             that finishes"
        ),
        Some(true) => format!(
            "Kept as \"{name}\", with its beats and readings only (the sound was deleted). \
             Every pane reads it like any other take"
        ),
    }
}

/// The hour charts and table, taking the rest of the pane and scrolling
/// in it, their bar drawn at rest, from the top each time the pane is
/// shown; `so_far` while the run goes on, its newest hour still filling.
fn hour_area(
    ui: &mut egui::Ui,
    hours: &[power_reserve::Hour],
    so_far: bool,
    shown: [bool; 3],
    placed: Option<&Placed>,
) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    let whole = charted_hours(hours, so_far);
    let charts = reserve_charts(&hours[..whole], shown);
    let charts: Vec<&hour_steps::Chart> = charts.iter().collect();
    let spans: Vec<(f64, f64)> = match placed {
        Some(p) => p.spans[..whole].to_vec(),
        None => hours[..whole]
            .iter()
            .map(|h| (f64::from(h.hour), f64::from(h.hour) + h.span_s / 3600.0))
            .collect(),
    };
    let labels = placed.map(|p| &p.labels[..]);
    // The hour under the pointer last frame, in the table or a chart.
    let id = egui::Id::new("reserve hover");
    let hover: Option<usize> = ui.data(|d| d.get_temp(id)).flatten();
    let room = ui.available_rect_before_wrap();
    let table_w = table_width(ui, hours, labels) + ui.spacing().scroll.allocated_width();
    let gap = theme::GAP;
    let words = |h: usize| axis_words(&hours[h], labels.map(|l| l[h].as_str()));
    let chart_hover = hover.filter(|&h| h < whole);
    let now = if whole == 0 || charts.is_empty() {
        table_scroll(ui, room, (hours, labels), hover)
    } else if room.width() - table_w - gap >= CHARTS_MIN_W {
        // The charts beside the table (#1729), the pane's height, or
        // their least in a column of their own that scrolls when the pane
        // is shorter (Hugh on #1761).
        let split = room.left() + table_w;
        let table = egui::Rect::from_x_y_ranges(room.left()..=split, room.y_range());
        let column = egui::Rect::from_x_y_ranges(split + gap..=room.right(), room.y_range());
        let now = table_scroll(ui, table, (hours, labels), hover);
        let high = column.height().max(hour_steps::read_h(charts.len()));
        let at = ui
            .scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                crate::theme::scroll(egui::ScrollArea::vertical())
                    .id_salt("reserve charts scroll")
                    .auto_shrink([false, false])
                    .max_height(column.height())
                    .show(ui, |ui| {
                        // Clear of the scroll bar where there is one.
                        let bar = if high > column.height() {
                            ui.spacing().scroll.allocated_width()
                        } else {
                            0.0
                        };
                        let size = egui::vec2(ui.available_width() - bar, high);
                        let (chart, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        hour_steps::stack(ui, chart, &charts, &spans, chart_hover, words)
                    })
                    .inner
            })
            .inner;
        now.or(at)
    } else {
        // Too narrow for both: the charts above the table, at least half
        // the pane, and the two scrolling together where they don't fit.
        let high = (room.height() / 2.0).max(hour_steps::read_h(charts.len()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
            run_scroll(ui, room)
                .show(ui, |ui| {
                    let size = egui::vec2(ui.available_width(), high);
                    let (chart, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let at = hour_steps::stack(ui, chart, &charts, &spans, chart_hover, words);
                    ui.add_space(gap);
                    hour_grid(ui, (hours, labels), hover).or(at)
                })
                .inner
        })
        .inner
    };
    ui.allocate_rect(room, egui::Sense::hover());
    if now != hover {
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_repaint();
    }
}

/// The least width the charts take beside the table, points (#1729):
/// narrower than this, they go above it. The Positions Test's the same.
pub(crate) const CHARTS_MIN_W: f32 = 320.0;

/// The hours' table in `rect`, scrolling, its titles pinned, the row
/// `hover` outlined. Gives the row under the pointer.
fn table_scroll(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    hours: Labelled,
    hover: Option<usize>,
) -> Option<usize> {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        run_scroll(ui, rect)
            .show(ui, |ui| hour_grid(ui, hours, hover))
            .inner
    })
    .inner
}

/// The scroll area of the pane's run in `rect`: back at its top whenever
/// it shows again, and never taller than its room, however little:
/// egui's least scrolled height of 64 would run the foot past a short
/// pane, out of reach of the wheel.
fn run_scroll(ui: &egui::Ui, rect: egui::Rect) -> egui::ScrollArea {
    let id = egui::Id::new("reserve run scroll");
    let pass = ui.ctx().cumulative_pass_nr();
    let last = ui.ctx().data_mut(|d| {
        let last = d.get_temp::<u64>(id);
        d.insert_temp(id, pass);
        last
    });
    let area = crate::theme::scroll(egui::ScrollArea::both())
        .id_salt(id)
        .auto_shrink([false, false])
        .min_scrolled_height(0.0)
        .max_height(rect.height().max(0.0))
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);
    if last.is_none_or(|l| l + 1 < pass) {
        area.vertical_scroll_offset(0.0)
    } else {
        area
    }
}

/// The hour under the hover line, as the bottom chart names it: "4–5 h ·
/// read 100%" (#1729).
fn axis_words(h: &power_reserve::Hour, label: Option<&str>) -> String {
    let label = label.map_or_else(|| hour_label(h), str::to_string);
    match h.read_share() {
        Some(r) => format!("{label} · read {}%", fixed_text(100.0 * r, 0)),
        None => label,
    }
}

/// How many of `hours` the charts draw: none before the first whole hour
/// (app.md, #1961); while the run goes on (`so_far`) its whole hours, as
/// each is whole; once it has ended, all of them, the last part hour too.
fn charted_hours(hours: &[power_reserve::Hour], so_far: bool) -> usize {
    let whole = hours.iter().take_while(|h| h.whole()).count();
    if so_far || whole == 0 {
        whole
    } else {
        hours.len()
    }
}

/// The kinds charted of those `shown`: each with a figure in some hour,
/// so no chart stands empty on a made-up scale (#1961).
fn charted_kinds(hours: &[power_reserve::Hour], shown: [bool; 3]) -> Vec<SeriesKind> {
    [
        SeriesKind::Rate,
        SeriesKind::Amplitude,
        SeriesKind::BeatError,
    ]
    .into_iter()
    .zip(shown)
    .filter(|&(kind, on)| on && hours.iter().any(|h| h.value(kind).is_some()))
    .map(|(kind, _)| kind)
    .collect()
}

/// The Power Reserve charts `shown` of rate, amplitude and beat error,
/// each hour's figure and ± as its table row gives it, grey where its cell
/// is (#1729); a kind with no figure has none ([`charted_kinds`]).
fn reserve_charts(hours: &[power_reserve::Hour], shown: [bool; 3]) -> Vec<hour_steps::Chart> {
    use hour_steps::{Chart, Step};
    let step = |k: SeriesKind, h: &power_reserve::Hour| -> Option<Step> {
        Some(Step {
            v: h.value(k)?,
            hover: h.hover_text(k)?,
            band: h.band(k),
            grey: h.grey(k),
        })
    };
    charted_kinds(hours, shown)
        .into_iter()
        .map(|kind| Chart {
            kind,
            steps: hours.iter().map(|h| step(kind, h)).collect(),
            unit: timegrapher_core::position_line::unit_of(kind),
            signed: kind == SeriesKind::Rate,
            axis: power_reserve::chart_axis(hours, kind),
        })
        .collect()
}

/// The least height the pane's run needs under its toolbar once it has
/// hours: its line and the charts it draws at a height that reads, the
/// table scrolling beside or under them; with no chart (none whole yet,
/// none with a figure, or all off, #1852), its line and the table's
/// titles and first row whole (#1962); none before an hour. The Paper
/// Strip above gives room for it, down to its own least.
pub fn least_h(test: Option<&Test>, shown: [bool; 3]) -> Option<f32> {
    let t = test?;
    let (hours, so_far) = match t.results.as_ref() {
        Some(r) => (&r.hours[..], false),
        None => (&t.so_far[..], true),
    };
    if hours.is_empty() {
        return None;
    }
    let charted = &hours[..charted_hours(hours, so_far)];
    let n = charted_kinds(charted, shown).len();
    // The line 22 over it, 12 under it.
    if n > 0 {
        return Some(22.0 + hour_steps::read_h(n) + 12.0);
    }
    // The titles two rows of 22, name over unit, then the first row
    // whole; the rest scroll.
    Some(22.0 + 3.0 * 22.0 + 12.0)
}

/// A run stopped by hand after `hours` whole hours, for the tests.
#[cfg(test)]
pub fn finished_run(hours: u32) -> Test {
    let beats: Vec<Beat> = (0..160)
        .map(|i| Beat {
            index: i,
            time: i as f64 * 0.2,
            quality: 1.0,
        })
        .collect();
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&beats, 0.2, 32.0);
    t.stop();
    t.finish(|s| s);
    if let Some(r) = t.results.as_mut() {
        r.hours = (0..hours)
            .map(|h| power_reserve::Hour {
                hour: h,
                span_s: 3600.0,
                rate_s_per_day: Some(6.5),
                amplitude_deg: Some(281.0),
                beat_error_ms: Some(0.4),
                beat_error_source: None,
                rate_se: None,
                amplitude_se: None,
                beat_error_se: None,
                caveats: Vec::new(),
                read_s: 3500.0,
                bph: Some(28_800),
            })
            .collect();
    }
    t
}

/// The height a run of `hours` reads well in: the toolbar and the run's
/// line, two charts of a readable height when it draws any of those
/// `shown` ([`charted_hours`], [`charted_kinds`]), and the table; with no
/// chart, the line and the table alone, so no room stands empty under it
/// (#1962). `so_far` while the run goes on.
pub fn run_h(hours: &[power_reserve::Hour], so_far: bool, shown: [bool; 3]) -> f32 {
    let row_h = 22.0;
    let charted = &hours[..charted_hours(hours, so_far)];
    let charts = if charted_kinds(charted, shown).is_empty() {
        0.0
    } else {
        2.0 * 160.0
    };
    60.0 + charts + 8.0 + (hours.len() as f32 + 2.0) * row_h
}

/// A value written by core's figure rule `text`, or a dash; its unit is
/// in the column's title.
fn cell(v: Option<f64>, text: impl Fn(f64) -> String) -> String {
    v.map_or_else(|| "–".to_string(), text)
}

/// The hour column's words: "0–1 h", and the last part hour a range of
/// the same form, its end in tenths of an hour, "46–46.4 h", never 46.0 or
/// the next whole hour (Hugh's ruling on #1086).
fn hour_label(h: &power_reserve::Hour) -> String {
    if h.whole() {
        return format!("{}–{} h", h.hour, h.hour + 1);
    }
    let tenths = (h.span_s / 360.0).round().clamp(1.0, 9.0);
    format!(
        "{}–{} h",
        h.hour,
        fixed_text(f64::from(h.hour) + tenths / 10.0, 1)
    )
}

/// A part hour's exact length, in its label's hover; whole seconds, as the
/// run's own words count them.
fn part_hour_hover(h: &power_reserve::Hour) -> Option<(String, bool)> {
    (!h.whole()).then(|| {
        (
            format!(
                "A part hour: {} past {} h",
                length_text(power_reserve::whole_s(h.span_s)),
                h.hour
            ),
            false,
        )
    })
}

/// What the grey beat errors mean, in their key and the Beat Error title's
/// hover: one text for both.
macro_rules! dim_key {
    () => {
        timegrapher_core::grey_beat_error_key!()
    };
}

/// Whether a beat error is dimmed: one not taken from the unlock (from
/// the drop, or its source not recorded). The one rule for every table
/// that shows beat errors, Power Reserve and Positions Test (#1076).
pub fn beat_error_dimmed(source: Option<BeatErrorSource>) -> bool {
    BeatErrorSource::greyed(source)
}

/// The dimming's key, over a table so it is in view with the rows, only
/// when a row is dimmed (Hugh's rulings on Walter's walks of #1079 and
/// #1081).
pub fn dim_key(ui: &mut egui::Ui, any_dimmed: bool) {
    if any_dimmed {
        ui.label(RichText::new(dim_key!()).color(theme::pal(ui).text_secondary));
    }
}

/// What a grey amplitude or beat error read from few windows in the Power
/// Reserve table means.
pub const THIN_KEY: &str =
    "Grey amplitudes and beat errors: read from few of the hour's windows; the hover says how many.";

/// The hour's coverage caveat for `figure`, when the figure is shown and
/// stands on under 60% of its windows (core's caveat, #1429, #1439): the
/// cell is dimmed and the caveat is in its hover. Amplitude and beat error
/// alike, one rule.
fn thin(h: &power_reserve::Hour, figure: Figure) -> Option<String> {
    h.thin(figure).and_then(|c| c.long(None))
}

/// The hour's beat error's hover and whether it is grey: its source in
/// words, then core's word on why it is from the drop where it is (the
/// unlock not found, or inconsistent, #1439), then its coverage caveat
/// when thin ([`thin`]).
fn beat_error_hover(h: &power_reserve::Hour) -> (String, bool) {
    let src = h.beat_error_source;
    let mut words = vec![beat_error_source_label(src).to_string()];
    words.extend(
        h.caveats
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    timegrapher_core::measure::Caveat::BeatErrorFromDrop { .. }
                )
            })
            .filter_map(|c| c.long(None)),
    );
    words.extend(thin(h, Figure::BeatError));
    (words.join(". "), h.grey(SeriesKind::BeatError))
}

/// Whether an hour's BE Angle is grey: its beat error or its amplitude
/// is ([`beat_error_hover`], [`thin`]).
fn angle_grey(h: &power_reserve::Hour) -> bool {
    h.be_angle().is_some() && (beat_error_hover(h).1 || thin(h, Figure::Amplitude).is_some())
}

/// Whether any of the hour's amplitude or beat error is thin ([`thin`]).
fn any_thin(h: &power_reserve::Hour) -> bool {
    [Figure::Amplitude, Figure::BeatError]
        .into_iter()
        .any(|f| thin(h, f).is_some())
}

/// The Power Reserve table's key, one line, naming each kind of grey cell
/// its rows hold; none when no cell is grey.
fn hour_key_text(hours: &[power_reserve::Hour]) -> Option<String> {
    let parts: Vec<&str> = [
        (
            hours.iter().any(power_reserve::Hour::beat_error_off_unlock),
            dim_key!(),
        ),
        (hours.iter().any(any_thin), THIN_KEY),
    ]
    .into_iter()
    .filter_map(|(on, t)| on.then_some(t))
    .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The key's words: for the Dynamic Poise pane's Info panel (#1537), and
/// for tests that look for it as drawn.
pub const DIM_KEY_TEXT: &str = dim_key!();

/// The Beat Error column's hover ends with the key.
pub fn beat_error_hint(lead: &str) -> String {
    format!("{lead} {}", dim_key!())
}

/// The table's titles: each name, its unit under it (none for Hours),
/// and what the column holds (Hugh's ruling on #1086).
pub(crate) const HOUR_COLUMNS: [(&str, &str, &str); 6] = [
    (
        power_reserve::HOURS_COLUMN.0,
        "",
        power_reserve::HOURS_COLUMN.1,
    ),
    (
        "Rate",
        "s/d",
        "The hour's rate: seconds a day gained (+) or lost (−)",
    ),
    ("Amplitude", "°", "The hour's amplitude"),
    (
        "Beat Error",
        "ms",
        concat!(
            "The hour's beat error as a size, from the unlock, or from the drop in an hour \
             where the unlock isn't found. ",
            dim_key!()
        ),
    ),
    (be_angle::NAME, "°", be_angle::COLUMN_HINT),
    power_reserve::READ_COLUMN,
];

/// A title as drawn: its words, its hover, the cell, and where its name
/// and its unit lie.
struct Title {
    name: &'static str,
    unit: &'static str,
    hint: &'static str,
    cell: egui::Rect,
    name_at: egui::Pos2,
    unit_at: egui::Pos2,
}

/// Why an hour's Read (%) is a dash: its times can't belong to a real
/// hour (core `Hour::read_share`).
const NO_READ_SHARE: &str = "Not shown: this hour's reading time is longer than the hour";

/// A table cell: its text, and the words of its hover with whether it is
/// dimmed (a beat error's source; why a share is missing).
type Cell = (String, Option<(String, bool)>);

/// The table itself: the hour named at the left, the figures right-aligned
/// under their titles.
fn hour_grid(ui: &mut egui::Ui, hours: Labelled, hover: Option<usize>) -> Option<usize> {
    let pal = theme::pal(ui);
    let rows = labelled_rows(hours);
    let widths = column_widths(ui, &rows);
    let row_h = ui.spacing().interact_size.y;
    let put = |ui: &mut egui::Ui, c: usize, text: RichText| {
        if c == 0 {
            return ui.label(text);
        }
        // One cell, its column's width, the figure at its right.
        ui.allocate_ui_with_layout(
            egui::vec2(widths[c], row_h),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.set_min_width(widths[c]);
                ui.label(text)
            },
        )
        .inner
    };
    let mut titles = Vec::new();
    let mut spans: Vec<egui::Rect> = Vec::new();
    let grid = egui::Grid::new("reserve hours")
        .striped(true)
        .spacing([COLUMN_GAP, GRID_GAP])
        .show(ui, |ui| {
            for (c, (name, unit, hint)) in HOUR_COLUMNS.into_iter().enumerate() {
                titles.push(title(ui, (name, unit, hint), widths[c], c > 0));
            }
            ui.end_row();
            for row in &rows {
                let mut span = egui::Rect::NOTHING;
                for (c, (text, source)) in row.iter().enumerate() {
                    // A beat error not from the unlock and a thin
                    // amplitude dimmed, and every beat error's source in
                    // words.
                    let colour = if source.as_ref().is_some_and(|s| s.1) {
                        pal.text_secondary
                    } else {
                        pal.text
                    };
                    let r = put(ui, c, RichText::new(text).color(colour));
                    span = span.union(r.rect);
                    if let Some((words, _)) = source {
                        r.on_hover_text(words.as_str());
                    }
                }
                spans.push(span);
                ui.end_row();
            }
        });
    // Each row's band, the gaps around it included, so the pointer is
    // always over one row or the next.
    let band = |r: egui::Rect| r.expand2(egui::vec2(COLUMN_GAP / 2.0, GRID_GAP / 2.0));
    // The hovered hour's row outlined (#1729).
    if let Some(r) = hover.and_then(|h| spans.get(h)) {
        ui.painter().rect_stroke(
            band(*r),
            egui::CornerRadius::same(2),
            egui::Stroke::new(1.0_f32, pal.text_secondary),
            egui::StrokeKind::Inside,
        );
    }
    pin_titles(ui, &titles, grid.response.rect, rows.len());
    let pointer = ui.ctx().pointer_hover_pos()?;
    if !ui.clip_rect().contains(pointer) {
        return None;
    }
    spans.iter().position(|r| band(*r).contains(pointer))
}

/// The gap between the table's columns, points.
const COLUMN_GAP: f32 = 18.0;

/// Hours, and the words that name each in place of its own hours: a
/// run-down's, at its hours since the wind (#3272).
type Labelled<'a> = (&'a [power_reserve::Hour], Option<&'a [String]>);

/// A run-down's hours placed from the wind: each hour's span on the
/// chart's axis and its row's words ([`timegrapher_core::plan::run_down`]).
pub struct Placed {
    pub spans: Vec<(f64, f64)>,
    pub labels: Vec<String>,
}

/// [`hour_rows`], each named by its label where it has one.
fn labelled_rows((hours, labels): Labelled) -> Vec<[Cell; 6]> {
    let mut rows = hour_rows(hours);
    if let Some(labels) = labels {
        for (row, label) in rows.iter_mut().zip(labels) {
            row[0] = (label.clone(), None);
        }
    }
    rows
}

/// The table's rows: for each hour, each cell's text, and the words of
/// its hover with whether it is dimmed.
fn hour_rows(hours: &[power_reserve::Hour]) -> Vec<[Cell; 6]> {
    // Each cell: its text, and the words of its source with whether it is
    // dimmed, for a beat error not from the unlock.
    hours
        .iter()
        .map(|h| {
            if let Some(row) = unread_row(h) {
                return row;
            }
            [
                (hour_label(h), part_hour_hover(h)),
                (
                    cell(h.rate_s_per_day, |v| {
                        true_minus(&figure(v, None, base_digits::RATE, true))
                    }),
                    // Grey when thin, as the amplitude (Norm on #1761).
                    thin(h, Figure::Rate).map(|w| (w, true)),
                ),
                (
                    cell(h.amplitude_deg, |v| {
                        figure(v, None, base_digits::AMPLITUDE, false)
                    }),
                    thin(h, Figure::Amplitude).map(|w| (w, true)),
                ),
                (
                    cell(h.beat_error_ms.map(f64::abs), |v| {
                        figure(v, None, base_digits::BEAT_ERROR, false)
                    }),
                    // Its source in words, why it is from the drop
                    // where it is, and its coverage caveat when thin
                    // (#1439).
                    Some(beat_error_hover(h)),
                ),
                // Grey when its beat error or amplitude is (Hugh's spec).
                (
                    h.be_angle().map_or_else(|| "–".to_string(), |a| a.number()),
                    angle_grey(h).then(|| (be_angle::COLUMN_HINT.to_string(), true)),
                ),
                // A dash says why in its hover (Walter's walk of #1084).
                (
                    cell(h.read_share(), |v| fixed_text(100.0 * v, 0)),
                    h.read_share()
                        .is_none()
                        .then(|| (NO_READ_SHARE.into(), false)),
                ),
            ]
        })
        .collect()
}

/// The row of an hour that was heard but has no figure, saying why in
/// place of a row of dashes: its beats too irregular for a regular beat,
/// as every surface says it (#1967, the end of a run-down). None for an
/// hour with a figure, or with nothing heard.
fn unread_row(h: &power_reserve::Hour) -> Option<[Cell; 6]> {
    use timegrapher_core::measure::{no_watch_reason_in, no_watch_said, NO_WATCH_TITLE};
    let none = h.rate_s_per_day.is_none() && h.amplitude_deg.is_none();
    if !none || h.beat_error_ms.is_some() || h.read_s <= 0.0 {
        return None;
    }
    let (head, why) = match no_watch_reason_in(&h.caveats) {
        Some(_) => (
            NO_WATCH_TITLE.to_string(),
            format!(
                "{}. {}",
                no_watch_said(&h.caveats, None, h.bph).trim_end_matches('.'),
                timegrapher_core::session::NO_READINGS
            ),
        ),
        None => ("–".to_string(), UNREAD_HOUR.to_string()),
    };
    let dash = || ("–".to_string(), Some((why.clone(), true)));
    Some([
        (hour_label(h), part_hour_hover(h)),
        (head, Some((why.clone(), true))),
        dash(),
        dash(),
        dash(),
        (
            cell(h.read_share(), |v| fixed_text(100.0 * v, 0)),
            h.read_share()
                .is_none()
                .then(|| (NO_READ_SHARE.into(), false)),
        ),
    ])
}

/// Why an hour heard has no figure, where its beats were not judged
/// irregular: none of its stretches held enough to read.
const UNREAD_HOUR: &str =
    "Heard, but too little of this hour held together to read a rate, amplitude or beat error.";

/// The width of the table of `hours`, its stripes' edges included.
fn table_width(ui: &egui::Ui, hours: &[power_reserve::Hour], labels: Option<&[String]>) -> f32 {
    let widths = column_widths(ui, &labelled_rows((hours, labels)));
    widths.iter().sum::<f32>() + COLUMN_GAP * (widths.len() - 1) as f32 + 4.0
}

/// Each column as wide as its title or its widest figure, a point to
/// spare for the bold title.
fn column_widths(ui: &egui::Ui, rows: &[[Cell; 6]]) -> Vec<f32> {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let wide = |t: &str| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
    };
    HOUR_COLUMNS
        .iter()
        .enumerate()
        .map(|(c, (head, unit, _))| {
            rows.iter()
                .map(|r| wide(&r[c].0))
                .fold((wide(head) + 1.0).max(wide(unit)), f32::max)
        })
        .collect()
}

/// One title's cell, `w` wide: its name, and its unit on its own line
/// under it in plain secondary text, at the right over figures (`right`)
/// and at the left over the hours.
fn title(
    ui: &mut egui::Ui,
    (name, unit, hint): (&'static str, &'static str, &'static str),
    w: f32,
    right: bool,
) -> Title {
    let pal = theme::pal(ui);
    let align = if right {
        egui::Align::Max
    } else {
        egui::Align::Min
    };
    let r = ui.allocate_ui_with_layout(
        egui::vec2(w, ui.spacing().interact_size.y),
        egui::Layout::top_down(align),
        |ui| {
            ui.set_min_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            // Words that take no pointer, so the whole cell, name and unit,
            // gives the column's hover (Hugh's ruling on #1592).
            let words = |ui: &mut egui::Ui, t: RichText| {
                ui.add(egui::Label::new(t).selectable(false))
                    .rect
                    .left_top()
            };
            let n = words(ui, RichText::new(name).strong().color(pal.text_secondary));
            // An empty line where there is no unit, so every name sits at
            // the cell's top.
            let u = words(ui, RichText::new(unit).color(pal.text_secondary));
            (n, u)
        },
    );
    let (name_at, unit_at) = r.inner;
    let cell = r.response.rect;
    ui.interact(cell, ui.id().with(("title", name)), egui::Sense::hover())
        .on_hover_text(hint);
    Title {
        name,
        unit,
        hint,
        cell,
        name_at,
        unit_at,
    }
}

/// The table's titles kept in view: once they scroll above the pane's
/// top while rows still show, drawn again there over the rows, so each
/// figure keeps its unit in sight (Walter's walk of #1055). The band under
/// them reaches down to the first row that shows whole, so no row shows
/// cut, and they sit at its foot, tight over that row as in their own
/// place. The pinned titles keep their hovers. What the grey cells mean
/// is in the Info panel (#1528). `table` is the whole table, titles
/// and `rows` rows of hours.
fn pin_titles(ui: &mut egui::Ui, titles: &[Title], table: egui::Rect, rows: usize) {
    let top = ui.clip_rect().top();
    let Some(head) = titles.iter().map(|t| t.cell).reduce(|a, b| a.union(b)) else {
        return;
    };
    // The first hour's row, and from one hour's top to the next's, the
    // gap between included.
    let first_row = head.bottom() + GRID_GAP;
    let pitch = (table.bottom() - first_row + GRID_GAP) / rows.max(1) as f32;
    let next = ((top + head.height() + GRID_GAP - first_row) / pitch)
        .ceil()
        .max(0.0);
    let band_bottom = first_row + next * pitch;
    if head.top() >= top || table.bottom() <= band_bottom {
        return;
    }
    // The titles at the band's foot.
    let titles_top = band_bottom - GRID_GAP - head.height();
    let dy = titles_top - head.top();
    let pal = theme::pal(ui);
    let painter = ui.painter();
    painter.rect_filled(
        // As wide and as deep as egui's row stripes, which reach 2 pt past
        // the table at each side and half the gap above and below a row,
        // so no hidden row's stripe edges show round it.
        egui::Rect::from_x_y_ranges(
            table.x_range().expand(2.0),
            top..=band_bottom - GRID_GAP / 2.0,
        ),
        0.0,
        pal.card,
    );
    let font = egui::TextStyle::Body.resolve(ui.style());
    let down = egui::vec2(0.0, dy);
    for t in titles {
        for (words, at) in [(t.name, t.name_at), (t.unit, t.unit_at)] {
            painter.text(
                at + down,
                egui::Align2::LEFT_TOP,
                words,
                font.clone(),
                pal.text_secondary,
            );
        }
    }
    // Over the rows they cover, so their hovers win.
    for t in titles {
        ui.interact(
            t.cell.translate(down),
            ui.id().with(("pinned title", t.name)),
            egui::Sense::hover(),
        )
        .on_hover_text(t.hint);
    }
}

/// The gap between the table's rows, points.
const GRID_GAP: f32 = 3.0;

/// The dialog for saving the run as a CSV file, starting in `dir`.
pub fn csv_dialog(dir: &std::path::Path) -> rfd::FileDialog {
    let stamp: String = timegrapher_core::recorder::utc(std::time::SystemTime::now())
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'T')
        .take(15)
        .collect();
    let mut d = rfd::FileDialog::new()
        .set_title("Save the Power Reserve Test as CSV")
        .set_file_name(format!("power-reserve-{stamp}Z.csv"))
        .add_filter("CSV", &["csv"]);
    if dir.is_dir() {
        d = d.set_directory(dir);
    }
    d
}

/// The run as text with `sep` between columns, for Copy and a CSV file:
/// the run, then the hours. Each field is quoted by core [`csv::field`].
pub fn results_text(r: &Results, watch: &str, sep: char) -> String {
    let mut out = String::new();
    let line = |cells: &[String]| {
        cells
            .iter()
            .map(|c| csv::field(c, sep))
            .collect::<Vec<_>>()
            .join(&sep.to_string())
            + "\n"
    };
    out += &line(&["Watch".into(), watch.into()]);
    if !r.started_utc.is_empty() {
        out += &line(&["Started (UTC)".into(), r.started_utc.clone()]);
    }
    out += &line(&["Position".into(), r.position.clone()]);
    out += &line(&[r.run_label().into(), r.run_words()]);
    out += &line(&["Ended".into(), r.ending_text()]);
    if let Some(w) = r.source.text() {
        out += &line(&["Read from".into(), w.into()]);
    }
    if let Some(w) = r.hours_words() {
        out += &line(&["Hours".into(), w]);
    }
    out += "\n";
    out += &line(&[
        "Hour".into(),
        "Length (s)".into(),
        "Rate (s/d)".into(),
        "Amplitude (deg)".into(),
        "Beat error (ms)".into(),
        "Beat error from".into(),
        format!("{} (deg)", be_angle::NAME),
        "Read (s)".into(),
    ]);
    // Core's figure rule, plain: no plus, an ASCII minus, never "-0".
    let num = |v: Option<f64>, d: usize| v.map_or_else(String::new, |x| fixed_text(x, d));
    for h in &r.hours {
        out += &line(&[
            h.hour.to_string(),
            fixed_text(h.span_s, 0),
            num(h.rate_s_per_day, base_digits::RATE),
            num(h.amplitude_deg, base_digits::AMPLITUDE),
            num(h.beat_error_ms.map(f64::abs), base_digits::BEAT_ERROR),
            // Empty when none is recorded, as for a figure not measured.
            h.beat_error_source
                .map_or_else(String::new, |s| s.to_string()),
            h.be_angle().map_or_else(String::new, |a| a.number()),
            fixed_text(h.read_s, 0),
        ]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test holds the rate under which the watch was heard last
    /// (`power_reserve::TestRate`): a first lock on noise gives way to the
    /// watch, and a later lock on noise or no lock doesn't move it (#2496,
    /// #1617, #1394; Trevor 101 on #2527).
    #[test]
    fn a_test_holds_the_rate_the_watch_is_heard_at() {
        // 32 s of clicks under a 72,000 lock, then the watch at 28,800.
        let mut b = beats(0.0, 32.0, 0.05);
        b.extend(beats(32.0, 732.0, 0.125));
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        let steps = [
            (Some(72_000), 30.0, 72_000),
            (Some(28_800), 40.0, 28_800),
            (None, 400.0, 28_800),
            (Some(72_000), 731.0, 28_800),
        ];
        for (lock, at, want) in steps {
            let upto = &b[..b.partition_point(|x| x.time <= at)];
            assert_eq!(t.hold_bph(upto, lock), Some(want), "at {at} s");
            assert_eq!(t.bph, Some(want), "at {at} s");
        }
    }

    fn beats(from: f64, to: f64, step: f64) -> Vec<Beat> {
        let n = ((to - from) / step).round() as i64;
        (0..n)
            .map(|i| Beat {
                index: i,
                time: from + i as f64 * step,
                quality: 1.0,
            })
            .collect()
    }

    #[test]
    fn a_run_ends_ten_minutes_after_the_last_beat_and_keeps_its_results() {
        let step = 0.125;
        // Beats before the test started don't count.
        let mut b = beats(0.0, 50.0, step);
        b.extend(beats(100.0, 4000.0, step));
        let mut t = Test::new(
            Position::CrownLeft,
            false,
            "2026-10-22T09:15:00Z".into(),
            90.0,
        );
        assert_eq!(t.update(&b, step, 4100.0), None);
        assert!(t.running());
        let last = 4000.0 - step;
        assert_eq!(t.update(&b, step, last + 600.0), Some(Ending::Stopped));
        assert!(!t.running());
        assert!((t.run_so_far_s() - (last - 100.0)).abs() < 1e-9);
        let r = t.finish(|s| s).unwrap();
        assert_eq!(r.position, "CL");
        assert!(!r.sound_kept);
        assert!((r.first_beat_s - 100.0).abs() < 1e-9);
        // Nothing moves once it has ended.
        assert_eq!(t.update(&b, step, 1e6), None);
    }

    /// #2502: the app writes a test's ending by core's one rule
    /// (`power_reserve::confirmed`), so a stop the beats it keeps don't
    /// show is written as not confirmed, and a real one as a stop.
    #[test]
    fn a_stop_the_kept_beats_dont_show_is_not_confirmed() {
        let step = 0.125;
        let b = beats(0.0, 1000.0, step);
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.update(&b, step, 1000.0);
        t.ending = Some(Ending::Stopped);
        let r = t.finish(|s| s).unwrap();
        assert_eq!(r.ending, Ending::StopNotConfirmed);
        assert_eq!(t.ending, Some(Ending::StopNotConfirmed));
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        let last = 1000.0 - step;
        assert_eq!(t.update(&b, step, last + 600.0), Some(Ending::Stopped));
        assert_eq!(t.finish(|s| s).unwrap().ending, Ending::Stopped);
    }

    #[test]
    fn stopped_by_hand_or_at_the_limit() {
        let step = 0.2;
        let b = beats(0.0, 1000.0, step);
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.update(&b, step, 1000.0);
        t.stop();
        assert_eq!(t.finish(|s| s).unwrap().ending, Ending::ByHand);
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        let far = beats(power_reserve::LIMIT_S - 10.0, power_reserve::LIMIT_S, step);
        let all: Vec<Beat> = b.into_iter().chain(far).collect();
        assert_eq!(
            t.update(&all, step, power_reserve::LIMIT_S),
            Some(Ending::Limit)
        );
        assert_eq!(gb(bytes_needed(48_000)), "27.6 GB");
        // A 24-bit microphone's sound is kept at 16 bits too.
        assert_eq!(bytes_per_hour(48_000), 48_000 * 2 * 3600);
        assert!(free_bytes(&std::env::temp_dir()).is_some_and(|b| b > 0));
    }

    #[test]
    fn the_results_copy_as_a_table() {
        let mut t = Test::new(Position::DialUp, true, "2026-10-22T16:15:00Z".into(), 0.0);
        t.update(&beats(0.0, 100.0, 0.2), 0.2, 100.0);
        t.stop();
        let mut r = t.finish(|s| s).unwrap().clone();
        r.hours = vec![power_reserve::Hour {
            hour: 0,
            span_s: 99.8,
            rate_s_per_day: Some(4.25),
            amplitude_deg: Some(281.4),
            beat_error_ms: Some(-0.4),
            beat_error_source: None,
            rate_se: None,
            amplitude_se: None,
            beat_error_se: None,
            caveats: Vec::new(),
            read_s: 90.0,
            bph: Some(28_800),
        }];
        let text = results_text(&r, "Pepsi, 1972", ',');
        assert!(text.starts_with("Watch,\"Pepsi, 1972\"\n"), "{text}");
        assert!(
            text.contains("Ended,Stopped by hand while the watch still ran"),
            "{text}"
        );
        assert!(
            // Beat error as its size, as every text gives it, and where it
            // came from: empty, as none is recorded for this hour; then
            // its BE Angle, 0.40 ms at 281° on 28,800 bph, to two
            // significant figures.
            text.ends_with("0,100,4.2,281,0.40,,1.4,90\n")
                || text.ends_with("0,100,4.3,281,0.40,,1.4,90\n"),
            "{text}"
        );
        // Whole seconds, as the run's own words count them: 99.8 s is
        // "1 min 39 s", never a second over.
        assert_eq!(hour_label(&r.hours[0]), "0–0.1 h");
        assert_eq!(
            part_hour_hover(&r.hours[0]).map(|h| h.0).as_deref(),
            Some("A part hour: 1:39 past 0 h")
        );
        // A run ending 22 min into its 47th hour reads "46–46.4 h"; one
        // ending a minute short of 47 h is never "46–47.0 h".
        let mut part = r.hours[0].clone();
        part.hour = 46;
        for (span, label) in [
            (1320.0, "46–46.4 h"),
            (3540.0, "46–46.9 h"),
            (60.0, "46–46.1 h"),
        ] {
            part.span_s = span;
            assert_eq!(hour_label(&part), label);
        }
    }

    #[test]
    fn a_watch_name_with_a_quote_or_a_tab_keeps_its_column() {
        // The table's fields are quoted by core `csv::field`, as the
        // Positions Test's are: a quote is doubled, and a tab is quoted
        // where tabs split the columns (the clipboard).
        let r = finished_run(1).results.unwrap();
        let csv = results_text(&r, "Dad's \"Pepsi\"", ',');
        assert!(csv.starts_with("Watch,\"Dad's \"\"Pepsi\"\"\"\n"), "{csv}");
        let tsv = results_text(&r, "Pepsi\t1972", '\t');
        assert!(tsv.starts_with("Watch\t\"Pepsi\t1972\"\n"), "{tsv}");
    }

    /// The run line's hover says only what is true of the take now: kept
    /// with its sound, its beats and readings being saved, or kept with
    /// them alone (Hugh's wording, Walter's walk of #1055).
    #[test]
    fn the_run_lines_hover_says_how_the_take_is_kept() {
        let name = "2026-10-25 23.17 Power Reserve";
        assert_eq!(
            kept_words(name, None),
            "Kept as \"2026-10-25 23.17 Power Reserve\". Every pane reads it like any other take"
        );
        assert_eq!(
            kept_words(name, Some(false)),
            "Kept as \"2026-10-25 23.17 Power Reserve\". Saving its beats and readings; the \
             sound is deleted when that finishes"
        );
        assert_eq!(
            kept_words(name, Some(true)),
            "Kept as \"2026-10-25 23.17 Power Reserve\", with its beats and readings only (the \
             sound was deleted). Every pane reads it like any other take"
        );
    }

    /// The last hours of a run-down, heard but too irregular for a
    /// regular beat, say so in the Rate column and every dash's hover,
    /// not dashes alone (#1967, the v1.1 shakedown).
    #[test]
    fn an_hour_heard_with_no_regular_beat_says_so() {
        use timegrapher_core::measure::{Caveat, NoWatchReason, NO_WATCH_TITLE};
        let mut t = finished_run(3);
        if let Some(r) = t.results.as_mut() {
            let h = &mut r.hours[2];
            h.rate_s_per_day = None;
            h.amplitude_deg = None;
            h.beat_error_ms = None;
            h.caveats = vec![Caveat::NoWatch {
                reason: NoWatchReason::Scatter,
            }];
        }
        let hours = t.results.unwrap().hours;
        let rows = hour_rows(&hours);
        assert_ne!(rows[1][1].0, NO_WATCH_TITLE, "an hour read is read");
        let last = &rows[2];
        assert_eq!(last[1].0, NO_WATCH_TITLE);
        for c in &last[1..5] {
            let why = &c.1.as_ref().expect("a hover").0;
            assert!(why.starts_with("No regular beat found"), "{why}");
            assert!(why.contains("no rate, amplitude or beat error"), "{why}");
        }
        assert_ne!(last[5].0, "–", "its Read (%) stays");
    }

    /// A run's hours whose beat error came from the drop: in the table
    /// that hour's beat error alone is dimmed and its hover says so, and
    /// its CSV row alone says "drop"; figures are written by core's rule,
    /// a rate that rounds to zero never "-0.0" (#1056).
    #[test]
    fn an_hour_from_the_drop_is_marked_and_says_so() {
        use timegrapher_core::session::BeatErrorSource;
        let mut t = finished_run(3);
        if let Some(r) = t.results.as_mut() {
            for h in &mut r.hours {
                h.beat_error_source = Some(BeatErrorSource::Unlock);
                h.rate_s_per_day = Some(-0.04);
            }
            r.hours[1].beat_error_source = Some(BeatErrorSource::Drop);
            r.hours[1].beat_error_ms = Some(-0.47);
        }
        let r = t.results.clone().unwrap();
        let csv = results_text(&r, "Pepsi", ',');
        let rows: Vec<&str> = csv
            .lines()
            .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
            .collect();
        assert_eq!(rows.len(), 3, "{csv}");
        assert!(rows[0].ends_with(",0.0,281,0.40,unlock,1.4,3500"), "{csv}");
        assert!(rows[1].ends_with(",0.0,281,0.47,drop,1.7,3500"), "{csv}");
        assert!(!csv.contains("-0.0"), "{csv}");
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut ink = (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT);
        let mut cells = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ink = (theme::pal(ui).text, theme::pal(ui).text_secondary);
                    pane(
                        ui,
                        Some(&t),
                        None,
                        ("Position", "Pepsi"),
                        true,
                        (false, [false; 3]),
                    );
                });
            });
            cells = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => Some((
                        s.galley.text().to_string(),
                        s.galley.job.sections.first().map(|f| f.format.color),
                        s.pos.y,
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        let colour =
            |text: &str| -> Vec<_> { cells.iter().filter(|c| c.0 == text).map(|c| c.1).collect() };
        assert_eq!(colour("0.47"), vec![Some(ink.1)], "{cells:?}");
        assert_eq!(colour("0.40"), vec![Some(ink.0); 2], "{cells:?}");
        // The rate written as the app writes a rate: zero takes no sign.
        assert_eq!(colour("0.0").len(), 3, "{cells:?}");
        // The dimming's key is in the Info panel, not over the table
        // (#1528): drawn only with the panel open.
        let key = "Grey beat errors: from the drop, or source not recorded.";
        assert!(colour(key).is_empty(), "{cells:?}");
        let open = drawn_texts(&ctx, &t, true);
        assert_eq!(
            open.iter()
                .filter(|c| c.0 == key)
                .map(|c| c.1)
                .collect::<Vec<_>>(),
            vec![Some(ink.1)],
            "{open:?}"
        );
    }

    /// An hour whose amplitude and beat error stand on under 60% of
    /// their windows (core's coverage caveats, #1429, #1439): those two
    /// alone are grey, the key says what grey means, and each hover is
    /// core's caveat (the beat error's after its source).
    #[test]
    fn thin_figures_are_grey_and_keyed() {
        use timegrapher_core::confidence::Figure;
        use timegrapher_core::measure::Caveat;
        use timegrapher_core::session::BeatErrorSource;
        let mut t = finished_run(3);
        let caveat = |reading, windows_used| Caveat::ReadingWindows {
            reading,
            windows_used,
            windows_in_span: 1800,
        };
        let (amp, be) = (
            caveat(Figure::Amplitude, 400),
            caveat(Figure::BeatError, 445),
        );
        if let Some(r) = t.results.as_mut() {
            for h in &mut r.hours {
                h.beat_error_source = Some(BeatErrorSource::Unlock);
            }
            r.hours[2].amplitude_deg = Some(262.0);
            r.hours[2].beat_error_ms = Some(5.93);
            r.hours[2].caveats = vec![amp, be];
        }
        let r = t.results.as_ref().unwrap();
        assert_eq!(thin(&r.hours[0], Figure::Amplitude), None);
        assert_eq!(thin(&r.hours[0], Figure::BeatError), None);
        assert_eq!(thin(&r.hours[2], Figure::Amplitude), amp.long(None));
        assert_eq!(thin(&r.hours[2], Figure::BeatError), be.long(None));
        assert_eq!(hour_key_text(&r.hours).as_deref(), Some(THIN_KEY));
        // No figure, nothing grey.
        let mut none = r.hours[2].clone();
        none.amplitude_deg = None;
        none.beat_error_ms = None;
        assert_eq!(thin(&none, Figure::Amplitude), None);
        assert_eq!(thin(&none, Figure::BeatError), None);
        // An hour with no beat error and no source greys nothing, so the
        // key says nothing of beat errors (Norm on #1761).
        none.beat_error_source = None;
        none.caveats.clear();
        assert_eq!(hour_key_text(std::slice::from_ref(&none)), None);
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut ink = (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT);
        let mut cells = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ink = (theme::pal(ui).text, theme::pal(ui).text_secondary);
                    pane(
                        ui,
                        Some(&t),
                        None,
                        ("Position", "Pepsi"),
                        true,
                        (false, [false; 3]),
                    );
                });
            });
            cells = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => Some((
                        s.galley.text().to_string(),
                        s.galley.job.sections.first().map(|f| f.format.color),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        let colour =
            |text: &str| -> Vec<_> { cells.iter().filter(|c| c.0 == text).map(|c| c.1).collect() };
        assert_eq!(colour("262"), vec![Some(ink.1)], "{cells:?}");
        assert_eq!(colour("281"), vec![Some(ink.0); 2], "{cells:?}");
        assert_eq!(colour("5.93"), vec![Some(ink.1)], "{cells:?}");
        assert_eq!(colour("0.40"), vec![Some(ink.0); 2], "{cells:?}");
        // Its key is in the Info panel (#1528).
        assert!(colour(THIN_KEY).is_empty(), "{cells:?}");
        let open = drawn_texts(&ctx, &t, true);
        assert_eq!(
            open.iter()
                .filter(|c| c.0 == THIN_KEY)
                .map(|c| c.1)
                .collect::<Vec<_>>(),
            vec![Some(ink.1)],
            "{open:?}"
        );
    }

    /// The texts the pane draws for `t` at 900 x 900, with the Info panel
    /// open (`info`) or not, and each one's colour.
    fn drawn_texts(
        ctx: &egui::Context,
        t: &Test,
        info: bool,
    ) -> Vec<(String, Option<egui::Color32>)> {
        let mut cells = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    pane(
                        ui,
                        Some(t),
                        None,
                        ("Position", "Pepsi"),
                        true,
                        (info, [true; 3]),
                    );
                });
            });
            cells = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => Some((
                        s.galley.text().to_string(),
                        s.galley.job.sections.first().map(|f| f.format.color),
                    )),
                    _ => None,
                })
                .collect();
        }
        cells
    }

    /// A title's hover shows over its name as well as its unit: the whole
    /// cell gives it (Hugh's ruling on #1592).
    #[test]
    fn a_titles_hover_shows_over_its_name_and_its_unit() {
        let t = finished_run(3);
        let hint = HOUR_COLUMNS[1].2;
        let ctx = egui::Context::default();
        theme::install(&ctx);
        ctx.style_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });
        let frame = |at: Option<egui::Pos2>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                events: at.map(egui::Event::PointerMoved).into_iter().collect(),
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    pane(
                        ui,
                        Some(&t),
                        None,
                        ("Position", "Pepsi"),
                        true,
                        (false, [true; 3]),
                    );
                });
            })
        };
        let texts = |out: &egui::FullOutput| -> Vec<(String, egui::Rect)> {
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => Some((
                        s.galley.text().to_string(),
                        s.galley.rect.translate(s.pos.to_vec2()),
                    )),
                    _ => None,
                })
                .collect()
        };
        let mut out = frame(None);
        for _ in 0..2 {
            out = frame(None);
        }
        let drawn = texts(&out);
        // The table's Rate title and the s/d under it: the lowest of each,
        // as the cards over the table have a Rate too.
        let lowest = |name: &str| {
            drawn
                .iter()
                .filter(|t| t.0 == name)
                .map(|t| t.1)
                .max_by(|a, b| a.top().total_cmp(&b.top()))
                .unwrap_or_else(|| panic!("no {name}: {drawn:?}"))
        };
        let (name, unit) = (lowest("Rate"), lowest("s/d"));
        assert!(unit.top() >= name.bottom() - 1.0, "{name:?} {unit:?}");
        for at in [name.center(), unit.center()] {
            let mut out = frame(Some(at));
            for _ in 0..2 {
                out = frame(None);
            }
            assert!(
                texts(&out).iter().any(|t| t.0 == hint),
                "no hover at {at:?}"
            );
        }
    }

    /// The run line's parts in their homes (#1528): the run and its
    /// ending in short in the title, a long take's source in a grey chip,
    /// and the run in full, where it's kept, the pauses and the grey keys
    /// in the Info panel, in that order, drawn only with it open.
    #[test]
    fn the_run_line_moves_into_its_homes() {
        let mut t = finished_run(2);
        assert_eq!(run_title(&t), "Ran 31 s \u{b7} Stopped by hand");
        if let Some(r) = t.results.as_mut() {
            r.source = power_reserve::Source::LongTake;
            r.hours[1].beat_error_source = Some(BeatErrorSource::Drop);
        }
        t.heard.pauses.push(power_reserve::Pause {
            from_s: 10.0,
            to_s: 20.0,
        });
        assert_eq!(
            run_title(&t),
            "Ran 31 s \u{b7} Stopped by hand \u{b7} Restarted once"
        );
        let hours = t.results.as_ref().unwrap().hours.clone();
        let lines = info_lines(&t, "Pepsi", &hours);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].starts_with("Ran 31 s in "), "{lines:?}");
        assert!(lines[0].contains("Read from a long take"), "{lines:?}");
        assert!(
            lines[1].starts_with("Beats stopped and came back 1 time "),
            "{lines:?}"
        );
        assert_eq!(lines[2], DIM_KEY_TEXT);
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let shut = drawn_texts(&ctx, &t, false);
        let has =
            |cells: &[(String, Option<egui::Color32>)], w: &str| cells.iter().any(|c| c.0 == w);
        let chip = power_reserve::Source::LongTake.chip().unwrap();
        assert!(has(&shut, &run_title(&t)) && has(&shut, chip), "{shut:?}");
        assert!(
            !shut.iter().any(|c| c.0.starts_with("Beats stopped")),
            "{shut:?}"
        );
        let open = drawn_texts(&ctx, &t, true);
        for l in &lines {
            assert!(has(&open, l), "{l}: {open:?}");
        }
    }

    /// A plan Cycle's run so far counts from the plan's wind, as its
    /// results will, so its title doesn't jump as it ends (Hugh 199 on
    /// #3291); a test outside a plan reads its own run, as before.
    #[test]
    fn a_plan_cycles_running_title_counts_from_the_wind() {
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        let beats: Vec<Beat> = (0..160)
            .map(|i| Beat {
                index: i,
                time: i as f64 * 0.2,
                quality: 1.0,
            })
            .collect();
        t.update(&beats, 0.2, 32.0);
        let own = run_title(&t);
        assert!(own.starts_with("32 s \u{b7} Running"), "{own}");
        // The Info line under it says what the title counts (Vernon 361).
        let info = info_lines(&t, "", &[]);
        assert_eq!(
            info[0],
            "Running in Dial Up (DU). The run so far, from the first beat heard to now."
        );
        t.wind_s = 24.0 * 3600.0;
        let from_wind = run_title(&t);
        assert!(
            from_wind.starts_with("24 h 00 min \u{b7} Running"),
            "{from_wind}"
        );
        let info = info_lines(&t, "", &[]);
        assert_eq!(
            info[0],
            "Running in Dial Up (DU). The power reserve so far, from the plan's full wind to now."
        );
        // Once ended, its title gives the power reserve from the wind too,
        // the figure its results keep (Vernon 361 on #3291).
        t.ending = Some(Ending::Stopped);
        let mut r = Results::of(&t.heard, Ending::Stopped, "", "DU", false, |s| s).unwrap();
        t.results = Some(r.clone());
        let own = run_title(&t);
        assert!(own.starts_with("Ran 31 s"), "{own}");
        let info = info_lines(&t, "", &[]);
        assert!(info[0].ends_with(power_reserve::RUN_MEASURED), "{info:?}");
        r.wind_s = 24.0 * 3600.0;
        t.results = Some(r);
        let from_wind = run_title(&t);
        assert!(from_wind.starts_with("Ran 24 h 00 min"), "{from_wind}");
        // And its Info line says the figure is from the plan's wind.
        let info = info_lines(&t, "", &[]);
        assert!(
            info[0].ends_with(
                "The power reserve is from the plan's full wind to the last beat heard, in \
                 true time."
            ),
            "{info:?}"
        );
    }

    /// A running run's title says how the beats stand: waiting for the
    /// first, running, or no beat for core's pause or longer, with the
    /// restarts so far; and its Info says when the run will end only
    /// once the beats have gone quiet (Trevor's review of #1538).
    #[test]
    fn a_running_runs_title_and_info_follow_the_beats() {
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        assert!(t.running());
        assert!(
            run_title(&t).ends_with(" \u{b7} Waiting for the first beats"),
            "{}",
            run_title(&t)
        );
        let beats: Vec<Beat> = (0..160)
            .map(|i| Beat {
                index: i,
                time: i as f64 * 0.2,
                quality: 1.0,
            })
            .collect();
        t.update(&beats, 0.2, 32.0);
        assert!(t.running());
        let steady = run_title(&t);
        assert!(steady.ends_with(" \u{b7} Running"), "{steady}");
        let ends = format!(
            "The run ends after {} min with no beat.",
            power_reserve::STOP_AFTER_S / 60.0
        );
        let info = info_lines(&t, "", &[]);
        assert!(!info[0].contains(&ends), "{info:?}");
        // Quiet for the pause and more, short of the stop.
        t.now_s = 31.8 + power_reserve::PAUSE_S + 60.0;
        assert!(t.running());
        let quiet = run_title(&t);
        assert!(quiet.contains(" \u{b7} No beat for "), "{quiet}");
        let info = info_lines(&t, "", &[]);
        assert!(
            info[0].starts_with("Running in ") && info[0].ends_with(&ends),
            "{info:?}"
        );
        // Just short of the pause: still running.
        t.now_s = 31.8 + power_reserve::PAUSE_S - 1.0;
        assert!(
            run_title(&t).ends_with(" \u{b7} Running"),
            "{}",
            run_title(&t)
        );
        assert!(!info_lines(&t, "", &[])[0].contains(&ends));
        // A restart shows while it runs.
        t.heard.pauses.push(power_reserve::Pause {
            from_s: 10.0,
            to_s: 20.0,
        });
        assert!(
            run_title(&t).ends_with(" \u{b7} Running \u{b7} Restarted once"),
            "{}",
            run_title(&t)
        );
    }

    /// A saved run's Info says where its take is kept, in the watch or
    /// in Unsorted, after the run and before the pauses and the keys; and
    /// each chart is titled with its series, over it (Hugh, #1528).
    #[test]
    fn a_saved_runs_info_says_where_it_is_kept() {
        let mut t = finished_run(2);
        t.saved = Some(PathBuf::from("/takes/2026-11-13 08.00 Power Reserve"));
        t.heard.pauses.push(power_reserve::Pause {
            from_s: 10.0,
            to_s: 20.0,
        });
        let hours = t.results.as_ref().unwrap().hours.clone();
        let lines = info_lines(&t, "Pepsi", &hours);
        // The run, where it's kept, the pauses, then the grey key: these
        // hours' beat errors have no recorded source.
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert_eq!(lines[3], DIM_KEY_TEXT);
        assert_eq!(
            lines[1],
            "Kept in Pepsi. Kept as \"2026-11-13 08.00 Power Reserve\". Every pane reads it \
             like any other take."
        );
        assert!(lines[2].starts_with("Beats stopped"), "{lines:?}");
        assert!(info_lines(&t, "", &hours)[1].starts_with("Kept in Unsorted. "));
        t.saving = true;
        assert_eq!(
            info_lines(&t, "Pepsi", &hours)[1],
            "Saving the take\u{2026}"
        );
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let drawn = drawn_texts(&ctx, &finished_run(3), false);
        // Each name twice: over its chart and over its column.
        for name in ["Rate", "Amplitude"] {
            assert_eq!(drawn.iter().filter(|c| c.0 == name).count(), 2, "{drawn:?}");
        }
    }

    /// An hour whose times can't belong to a real hour shows a dash in
    /// Read (%), and the dash's hover says why (Walter's walk of #1084).
    #[test]
    fn a_dashed_share_says_why_on_hover() {
        let mut t = finished_run(2);
        if let Some(r) = t.results.as_mut() {
            r.hours[1].read_s = 3700.0;
        }
        let ctx = egui::Context::default();
        theme::install(&ctx);
        ctx.style_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });
        let mut texts = Vec::new();
        let mut events = Vec::new();
        for pass in 0..5 {
            let out = ctx.run(
                egui::RawInput {
                    events: std::mem::take(&mut events),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        hour_grid(ui, (&t.results.as_ref().unwrap().hours, None), None);
                    });
                },
            );
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => Some((
                        s.galley.text().to_string(),
                        s.galley.rect.translate(s.pos.to_vec2()),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if pass == 1 {
                let dash = texts.iter().filter(|t| t.0 == "–").map(|t| t.1);
                let dash = dash.max_by(|a, b| a.left().total_cmp(&b.left()));
                events.push(egui::Event::PointerMoved(dash.expect("dash").center()));
            }
        }
        assert!(texts.iter().any(|t| t.0 == NO_READ_SHARE), "{texts:?}");
    }

    /// After a run, its charts above the table in a narrow pane take half
    /// its height, never less than their least, and nothing is cut at its
    /// foot: the hours' table ends inside the pane.
    #[test]
    fn a_finished_runs_charts_take_the_panes_height() {
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
        t.stop();
        t.finish(|s| s).unwrap();
        if let Some(r) = t.results.as_mut() {
            r.hours = (0..3)
                .map(|h| power_reserve::Hour {
                    hour: h,
                    span_s: 3600.0,
                    rate_s_per_day: Some(6.5),
                    amplitude_deg: Some(281.0),
                    beat_error_ms: Some(0.4),
                    beat_error_source: None,
                    rate_se: None,
                    amplitude_se: None,
                    beat_error_se: None,
                    caveats: Vec::new(),
                    read_s: 3500.0,
                    bph: Some(28_800),
                })
                .collect();
        }
        let ctx = egui::Context::default();
        theme::install(&ctx);
        // Each "0 h" axis label's height, and the foot of the last text.
        let drawn = |h: f32| {
            let mut texts = Vec::new();
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, h),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        pane(
                            ui,
                            Some(&t),
                            None,
                            ("Position", "Pepsi"),
                            true,
                            (false, [true; 3]),
                        );
                    });
                });
                // What shows: each text inside its clip.
                texts = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(t) => {
                            let r = t.galley.rect.translate(t.pos.to_vec2());
                            c.clip_rect
                                .intersects(r)
                                .then(|| (t.galley.text().to_string(), r))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            let zero: Vec<f32> = texts
                .iter()
                .filter(|t| t.0 == "0 h")
                .map(|t| t.1.bottom())
                .collect();
            // The hours' axis, once, under the bottom chart.
            assert_eq!(zero.len(), 1, "{texts:?}");
            // Nothing drawn starts below the pane: what doesn't fit is in
            // the table, which scrolls.
            assert!(texts.iter().all(|t| t.1.top() < h), "{texts:?}");
            let last = texts.iter().find(|t| t.0 == "2–3 h").map(|t| t.1.bottom());
            // The stack's top: the first chart's title row; the pane's
            // margin, the run line's inset.
            let top = texts
                .iter()
                .filter(|t| t.0 == "Rate")
                .map(|t| t.1.top())
                .fold(f32::INFINITY, f32::min);
            let margin = texts
                .iter()
                .find(|t| t.0.starts_with("Ran "))
                .map_or(0.0, |t| t.1.left());
            (zero[0] - top, h - margin - top, last)
        };
        // Too narrow for the charts beside the table: above it, at least
        // half the pane (Hugh on #1761), the hours' axis at the stack's
        // foot, within a point.
        let least = hour_steps::read_h(3);
        let (short, room, _) = drawn(380.0);
        assert!((short - least).abs() <= 1.0, "{short} {least} {room}");
        let (tall, room, last) = drawn(760.0);
        assert!(room / 2.0 > least, "{room} {least}");
        assert!((tall - room / 2.0).abs() <= 1.0, "{tall} {room}");
        // Room enough: the whole table shows.
        assert!(last.is_some_and(|b| b <= 760.0), "{last:?}");
    }

    /// A finished run in a short pane scrolls, by the wheel, to its
    /// Amplitude chart and its last hour, and opens again at its top; in a
    /// pane with room, its one hour's row shows whole.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "over the limit before it was set; split it (architecture guide, section 12)"
    )]
    fn a_short_panes_run_scrolls_to_its_last_hour_and_opens_at_its_top() {
        let run = |hours: u32| {
            let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
            t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
            t.stop();
            t.finish(|s| s).unwrap();
            if let Some(r) = t.results.as_mut() {
                r.hours = (0..hours)
                    .map(|h| power_reserve::Hour {
                        hour: h,
                        span_s: 3600.0,
                        rate_s_per_day: Some(6.5),
                        amplitude_deg: Some(281.0),
                        beat_error_ms: Some(0.4),
                        beat_error_source: None,
                        rate_se: None,
                        amplitude_se: None,
                        beat_error_se: None,
                        caveats: Vec::new(),
                        read_s: 3500.0,
                        bph: Some(28_800),
                    })
                    .collect();
            }
            t
        };
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let (w, h) = (600.0, 240.0);
        let pass = |t: Option<&Test>, h: f32, wheel: bool| {
            let at = egui::pos2(w / 2.0, h / 2.0);
            let mut events = vec![egui::Event::PointerMoved(at)];
            if wheel {
                events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -300.0),
                    modifiers: Default::default(),
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(t) = t {
                        pane(
                            ui,
                            Some(t),
                            None,
                            ("Position", "Pepsi"),
                            true,
                            (false, [true; 3]),
                        );
                    }
                });
            });
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => {
                        let r = s.galley.rect.translate(s.pos.to_vec2());
                        c.clip_rect
                            .contains_rect(r)
                            .then(|| (s.galley.text().to_string(), r))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let t = run(5);
        let shown = |texts: &[(String, egui::Rect)], what: &str| texts.iter().any(|t| t.0 == what);
        // The Rate chart's title row, its unit on the line under it over
        // the value axis, left of the name, at the top of what scrolls;
        // the table's titles put the unit under the name.
        let rate_scale = |texts: &[(String, egui::Rect)]| {
            texts.iter().filter(|t| t.0 == "Rate").any(|name| {
                texts.iter().any(|u| {
                    u.0 == "s/d"
                        && (u.1.top() - name.1.bottom()).abs() < 4.0
                        && u.1.right() <= name.1.left()
                })
            })
        };
        let mut texts = pass(Some(&t), h, false);
        texts = pass(Some(&t), h, false).into_iter().chain(texts).collect();
        assert!(rate_scale(&texts), "the top first: {texts:?}");
        assert!(
            texts
                .iter()
                .any(|t| t.0.starts_with("Ran ") && t.0.contains(" s · ")),
            "one line of the result: {texts:?}"
        );
        assert!(!shown(&texts, "4–5 h"), "{texts:?}");
        for _ in 0..12 {
            texts = pass(Some(&t), h, true);
        }
        assert!(
            shown(&texts, "4–5 h"),
            "the last hour, scrolled to: {texts:?}"
        );
        // A pane with under 64 points left under its line: the last hour
        // still scrolls whole into it.
        let low = 84.0;
        let mut texts = Vec::new();
        for _ in 0..30 {
            texts = pass(Some(&t), low, true);
        }
        let row = texts.iter().find(|t| t.0 == "4–5 h");
        assert!(
            row.is_some_and(|r| r.1.bottom() <= low),
            "{row:?} {texts:?}"
        );
        for _ in 0..60 {
            pass(Some(&t), h, false);
        }
        // The wheel's glide spent, away a pass and back: at the top again.
        for _ in 0..60 {
            pass(Some(&t), h, false);
        }
        assert!(!rate_scale(&pass(Some(&t), h, false)));
        pass(None, h, false);
        pass(Some(&t), h, false);
        let texts = pass(Some(&t), h, false);
        assert!(rate_scale(&texts), "{texts:?}");
        // Room for it all: the one hour's row whole, nothing to scroll.
        let one = run(1);
        pass(Some(&one), 520.0, false);
        let texts = pass(Some(&one), 520.0, false);
        let row = texts
            .iter()
            .find(|t| t.0 == "0–1 h")
            .unwrap_or_else(|| panic!("{texts:?}"));
        assert!(row.1.bottom() <= 520.0, "{row:?}");
        // Its unit in the column's title (Hugh's table rules).
        assert!(
            shown(&texts, "Amplitude") && shown(&texts, "°"),
            "{texts:?}"
        );
        assert!(shown(&texts, "280") || shown(&texts, "281"), "{texts:?}");
    }

    /// Every chart off (#1852): the table of hours and the line stand
    /// alone, no chart drawn, and the pane asks no room for charts.
    #[test]
    fn every_chart_off_leaves_the_table_and_line() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let t = finished_run(5);
        let texts = |shown: [bool; 3]| {
            let mut texts = Vec::new();
            for _ in 0..2 {
                let out = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        pane(ui, Some(&t), None, ("Position", ""), true, (false, shown));
                    });
                });
                texts = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            texts
        };
        let rates = |t: &[String]| t.iter().filter(|s| *s == "Rate").count();
        let all = texts([true; 3]);
        let none = texts([false; 3]);
        assert!(
            rates(&all) >= 2,
            "the table's heading and the chart's: {all:?}"
        );
        assert_eq!(rates(&none), 1, "the table's heading alone: {none:?}");
        assert!(none.iter().any(|s| s == "0–1 h"), "{none:?}");
        // All off, the room asked is the table's alone, under the charts'.
        let (charts, table) = (least_h(Some(&t), [true; 3]), least_h(Some(&t), [false; 3]));
        assert!(
            table.is_some_and(|table| charts.is_some_and(|c| table < c)),
            "{charts:?} {table:?}"
        );
    }

    /// The pane holds no more height than it shows: one line before a run,
    /// and one line while it runs until its first hours are measured.
    #[test]
    fn the_pane_holds_no_more_than_it_shows() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let height = |t: Option<&Test>, free: Option<(u64, u64)>| {
            let mut h = 0.0;
            let mut texts = Vec::new();
            for _ in 0..2 {
                let out = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let top = ui.cursor().top();
                        pane(ui, t, free, ("Position", ""), true, (false, [true; 3]));
                        h = ui.cursor().top() - top - ui.spacing().item_spacing.y;
                    });
                });
                texts = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            (h, texts)
        };
        // Ready: the toolbar's 28 points and one line in 64.
        let (h, texts) = height(None, Some((500_000_000_000, 100_000_000_000)));
        assert!(h <= 64.0 - 28.0, "{h}");
        assert_eq!(
            texts,
            ["Wind fully, set the position on the Position card, then press Start Test."]
        );
        // Running, before its first hours are measured: one line of run
        // time and state, with the toolbar, in 64.
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
        assert!(t.running());
        let (h, texts) = height(Some(&t), None);
        assert!(h <= 64.0 - 28.0, "{h}");
        assert_eq!(texts.len(), 1, "{texts:?}");
        assert!(texts[0].starts_with("32 s · "), "{texts:?}");
        // Ended with no hours yet: its one line.
        t.stop();
        let (h, texts) = height(Some(&t), None);
        assert!(h <= 64.0 - 28.0, "{h} {texts:?}");
        assert!(texts[0].starts_with("Ran "), "{texts:?}");
    }

    /// While a run goes on, its hours show as they come: a row for each,
    /// the hour in progress read like a finished run's last, and a chart
    /// point for each whole hour only; before its first whole hour, the
    /// table alone.
    #[test]
    fn a_running_test_shows_its_hours_so_far() {
        let hour = |h: u32, span_s: f64| power_reserve::Hour {
            hour: h,
            span_s,
            rate_s_per_day: Some(6.5),
            amplitude_deg: Some(281.0),
            beat_error_ms: Some(0.4),
            beat_error_source: None,
            rate_se: None,
            amplitude_se: None,
            beat_error_se: None,
            caveats: Vec::new(),
            read_s: span_s - 100.0,
            bph: Some(28_800),
        };
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
        assert!(t.running());
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let texts = |t: &Test| {
            let mut texts = Vec::new();
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, 700.0),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        pane(
                            ui,
                            Some(t),
                            None,
                            ("Position", "Pepsi"),
                            true,
                            (false, [true; 3]),
                        );
                    });
                });
                texts = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            texts
        };
        // The first hour filling: its row, no chart yet.
        t.so_far = vec![hour(0, 1588.0)];
        let shown = texts(&t);
        assert!(shown.iter().any(|s| s == "0–0.4 h"), "{shown:?}");
        assert!(!shown.iter().any(|s| s == "0 h"), "no chart: {shown:?}");
        // Two whole hours and the third filling: three rows, and the
        // charts reach the second hour's point only.
        t.so_far = vec![hour(0, 3600.0), hour(1, 3600.0), hour(2, 1588.0)];
        let shown = texts(&t);
        for row in ["0–1 h", "1–2 h", "2–2.4 h"] {
            assert!(shown.iter().any(|s| s == row), "{row}: {shown:?}");
        }
        assert_eq!(shown.iter().filter(|s| *s == "0 h").count(), 1, "{shown:?}");
        assert!(!shown.iter().any(|s| s == "3 h"), "{shown:?}");
        assert!(shown[0].starts_with("32 s · "), "{shown:?}");
    }

    /// A run stopped before its first whole hour (#1961): the table alone,
    /// no chart on a scale of its one figure; a kind no hour has a figure
    /// of draws no chart; and the pane asks room for its table's row,
    /// which shows whole in it (#1962), running or ended.
    #[test]
    fn a_run_without_a_whole_hour_shows_its_table_whole_and_no_chart() {
        let part = |amplitude: Option<f64>, span_s: f64| power_reserve::Hour {
            hour: 0,
            span_s,
            rate_s_per_day: Some(-165.2),
            amplitude_deg: amplitude,
            beat_error_ms: Some(2.45),
            beat_error_source: None,
            rate_se: None,
            amplitude_se: None,
            beat_error_se: None,
            caveats: Vec::new(),
            read_s: span_s - 10.0,
            bph: Some(28_800),
        };
        let ctx = egui::Context::default();
        theme::install(&ctx);
        // The texts drawn whole in a pane `h` under the toolbar.
        let texts = |t: &Test, h: f32| {
            let mut texts = Vec::new();
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, h),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            pane(
                                ui,
                                Some(t),
                                None,
                                ("Position", ""),
                                true,
                                (false, [true; 3]),
                            );
                        });
                });
                texts = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(s) => {
                            let r = s.galley.rect.translate(s.pos.to_vec2());
                            (c.clip_rect.contains_rect(r) && r.bottom() <= h)
                                .then(|| s.galley.text().to_string())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            texts
        };
        // Running, 1:28 into its first hour.
        let mut live = Test::new(Position::DialUp, true, String::new(), 0.0);
        live.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
        live.so_far = vec![part(Some(281.0), 88.0)];
        // Ended at 2 min, no amplitude read.
        let mut ended = Test::new(Position::DialUp, true, String::new(), 0.0);
        ended.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
        ended.stop();
        ended.finish(|s| s).unwrap();
        if let Some(r) = ended.results.as_mut() {
            r.hours = vec![part(None, 120.0)];
        }
        for (t, row) in [(&live, "0–0.1 h"), (&ended, "0–0.1 h")] {
            let least = least_h(Some(t), [true; 3]).expect("room for its row");
            let shown = texts(t, least);
            assert!(
                shown.iter().any(|s| s == row),
                "{row} whole in {least}: {shown:?}"
            );
            assert!(!shown.iter().any(|s| s == "0 h"), "no chart: {shown:?}");
        }
        // Whole hours with no amplitude: the Rate and Beat Error charts,
        // no Amplitude chart; its name once, the table's title.
        let mut gap = finished_run(3);
        if let Some(r) = gap.results.as_mut() {
            for h in &mut r.hours {
                h.amplitude_deg = None;
            }
            let kinds = charted_kinds(&r.hours, [true; 3]);
            assert_eq!(kinds, [SeriesKind::Rate, SeriesKind::BeatError]);
        }
        let shown = texts(&gap, 900.0);
        assert_eq!(
            shown.iter().filter(|s| *s == "Amplitude").count(),
            1,
            "{shown:?}"
        );
        assert!(
            shown.iter().filter(|s| *s == "Rate").count() >= 2,
            "{shown:?}"
        );
    }

    /// The room the pane grows to as a run ends, opens or first shows
    /// (Walter on #2019): the charts' only where it draws one, else its
    /// line and table alone, nothing empty under them.
    #[test]
    fn the_pane_grows_for_charts_only_where_it_draws_one() {
        let table_alone = |h: &[power_reserve::Hour]| run_h(h, false, [false; 3]);
        let mut run = finished_run(3);
        let hours = &mut run.results.as_mut().expect("run").hours;
        assert!(run_h(hours, false, [true; 3]) > table_alone(hours));
        // No amplitude read: the Amplitude chart alone draws nothing.
        for h in hours.iter_mut() {
            h.amplitude_deg = None;
        }
        assert_eq!(
            run_h(hours, false, [false, true, false]),
            table_alone(hours)
        );
        // Ended inside its first hour, or running in it: no chart.
        hours.truncate(1);
        hours[0].span_s = 120.0;
        assert!(!hours[0].whole());
        assert_eq!(run_h(hours, false, [true; 3]), table_alone(hours));
        assert_eq!(run_h(hours, true, [true; 3]), table_alone(hours));
    }

    /// A run of half a minute charts 0 h to 1 h, each hour named once,
    /// none "-0 h".
    #[test]
    fn a_short_runs_chart_names_each_hour_once() {
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
        t.stop();
        let mut r = t.finish(|s| s).unwrap().clone();
        r.hours = vec![power_reserve::Hour {
            hour: 0,
            span_s: 32.0,
            rate_s_per_day: Some(7.0),
            amplitude_deg: Some(281.0),
            beat_error_ms: Some(0.4),
            beat_error_source: None,
            rate_se: None,
            amplitude_se: None,
            beat_error_se: None,
            caveats: Vec::new(),
            read_s: 30.0,
            bph: Some(28_800),
        }];
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| charts(ui, &r.hours, 330.0, None));
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        let hours: Vec<_> = texts.iter().filter(|t| t.ends_with(" h")).collect();
        assert!(!hours.is_empty(), "{texts:?}");
        assert!(texts.iter().all(|t| !t.starts_with("-0")), "{texts:?}");
        // Three charts on one hour axis, named under the bottom one only
        // (#1729): 0 h and 1 h once each.
        for h in ["0 h", "1 h"] {
            assert_eq!(hours.iter().filter(|t| **t == h).count(), 1, "{texts:?}");
        }
        assert_eq!(hours.len(), 2, "{texts:?}");
    }

    /// The charts of `hours`, all three, stacked `h` tall from the top of
    /// `ui`, the hour `hover` marked.
    fn charts(ui: &mut egui::Ui, hours: &[power_reserve::Hour], h: f32, hover: Option<usize>) {
        let spans: Vec<(f64, f64)> = hours
            .iter()
            .map(|h| (f64::from(h.hour), f64::from(h.hour) + h.span_s / 3600.0))
            .collect();
        let made = reserve_charts(hours, [true; 3]);
        let refs: Vec<&hour_steps::Chart> = made.iter().collect();
        let rect =
            egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.max_rect().width(), h));
        hour_steps::stack(ui, rect, &refs, &spans, hover, |i| {
            axis_words(&hours[i], None)
        });
    }

    /// Whole hours at these rates, the rest of each the same.
    fn whole_hours(rates: &[f64]) -> Vec<power_reserve::Hour> {
        (0u32..)
            .zip(rates)
            .map(|(h, &rate)| power_reserve::Hour {
                hour: h,
                span_s: 3600.0,
                rate_s_per_day: Some(rate),
                amplitude_deg: Some(281.0),
                beat_error_ms: Some(0.4),
                beat_error_source: None,
                rate_se: None,
                amplitude_se: None,
                beat_error_se: None,
                caveats: Vec::new(),
                read_s: 3500.0,
                bph: Some(28_800),
            })
            .collect()
    }

    /// One hour hovered in the table or the charts is the same hour in
    /// both: its row outlined, its figures in the charts' title rows, and
    /// the hours under the bottom chart naming it (#1729).
    #[test]
    fn a_hovered_hour_shows_in_the_table_and_the_charts() {
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
        t.stop();
        t.finish(|s| s).unwrap();
        if let Some(r) = t.results.as_mut() {
            r.hours = whole_hours(&[4.5, 2.5, -1.5]);
        }
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 700.0));
        let run = |at: Option<egui::Pos2>| {
            let mut out = None;
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    events: at.map(egui::Event::PointerMoved).into_iter().collect(),
                    ..Default::default()
                };
                out = Some(ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        pane(
                            ui,
                            Some(&t),
                            None,
                            ("Position", "Pepsi"),
                            true,
                            (false, [true; 3]),
                        );
                    });
                }));
            }
            out.unwrap()
        };
        let texts = |out: &egui::FullOutput| -> Vec<(String, egui::Rect)> {
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.galley.rect.translate(t.pos.to_vec2()),
                    )),
                    _ => None,
                })
                .collect()
        };
        let at = |texts: &[(String, egui::Rect)], what: &str| {
            texts
                .iter()
                .find(|t| t.0 == what)
                .unwrap_or_else(|| panic!("{what}: {texts:?}"))
                .1
        };
        // The rows outlined: unfilled rects round a row's label.
        let outlined = |out: &egui::FullOutput, label: egui::Rect| {
            out.shapes.iter().any(|c| match &c.shape {
                egui::Shape::Rect(r) => {
                    r.fill == egui::Color32::TRANSPARENT
                        && r.stroke.width > 0.0
                        && r.rect.contains_rect(label)
                        && r.rect.height() < 40.0
                }
                _ => false,
            })
        };
        let still = run(None);
        let shown = texts(&still);
        let row = at(&shown, "1–2 h");
        assert!(!outlined(&still, row), "{shown:?}");
        // Over the second hour's row.
        let out = run(Some(row.center()));
        let shown = texts(&out);
        assert!(outlined(&out, at(&shown, "1–2 h")), "{shown:?}");
        for want in ["+2.5 s/d", "281°", "0.40 ms", "1–2 h · read 97%"] {
            assert!(shown.iter().any(|t| t.0 == want), "{want}: {shown:?}");
        }
        // Over the third hour in the Rate chart: its row outlined.
        let (two, rate) = (at(&shown, "2 h"), at(&shown, "Rate"));
        let x = two.center().x + 20.0;
        let charts_rate = shown
            .iter()
            .filter(|t| t.0 == "Rate")
            .map(|t| t.1)
            .max_by(|a, b| a.left().total_cmp(&b.left()))
            .unwrap_or(rate);
        let out = run(Some(egui::pos2(x, charts_rate.bottom() + 30.0)));
        let shown = texts(&out);
        assert!(outlined(&out, at(&shown, "2–3 h")), "{shown:?}");
        assert!(!outlined(&out, at(&shown, "1–2 h")), "{shown:?}");
        assert!(shown.iter().any(|t| t.0 == "−1.5 s/d"), "{shown:?}");
        // No hour label shows half hidden behind the hovered hour's words.
        let words = at(&shown, "2–3 h · read 97%");
        let crowded: Vec<_> = shown
            .iter()
            .filter(|t| t.0.ends_with(" h") && t.1.intersects(words.expand(2.0)))
            .collect();
        assert!(crowded.is_empty(), "{crowded:?}");
    }

    /// An 8.5 h run's charts start their plots at the same x, though the
    /// rate's labels are wider than the amplitude's and the last part hour
    /// has a rate but no amplitude; the hovered hour's value is in each
    /// title row with its unit, and the hours under the bottom chart name
    /// it with its Read % (#1729).
    #[test]
    fn the_two_charts_put_each_hour_at_the_same_x() {
        let rate = [3.2, 2.1, 1.4, 0.6, -0.8, -12.3, -44.1, -96.8, -150.5];
        let hours: Vec<_> = (0..9u32)
            .map(|h| power_reserve::Hour {
                hour: h,
                span_s: if h == 8 { 1800.0 } else { 3600.0 },
                rate_s_per_day: Some(rate[h as usize]),
                amplitude_deg: (h < 8).then(|| 292.0 - 9.0 * f64::from(h)),
                beat_error_ms: Some(0.4),
                beat_error_source: None,
                rate_se: None,
                amplitude_se: None,
                beat_error_se: None,
                caveats: Vec::new(),
                read_s: 3500.0,
                bph: Some(28_800),
            })
            .collect();
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut texts = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 600.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| charts(ui, &hours, 500.0, Some(5)));
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.galley.rect.translate(t.pos.to_vec2()).left(),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        let left = |name: &str| {
            texts
                .iter()
                .find(|t| t.0 == name)
                .unwrap_or_else(|| panic!("{name}: {texts:?}"))
                .1
        };
        let rate = left("Rate");
        for name in ["Amplitude", "Beat Error"] {
            assert!((left(name) - rate).abs() < 0.5, "{name}: {texts:?}");
        }
        for want in ["−12.3 s/d", "247°", "0.40 ms", "5–6 h · read 97%"] {
            assert!(texts.iter().any(|t| t.0 == want), "{want}: {texts:?}");
        }
    }

    /// A cycled run's Info, whole, in the user's Position Names (Hugh 167
    /// on #3114): waiting for the stand's first turn, it says where the
    /// run begins; running, where the stand holds the watch and the
    /// positions it turns through as the Positions menu names them; after
    /// a turn lost part way, no named position.
    #[test]
    fn a_cycled_runs_info_names_its_positions_as_the_menu_does() {
        use timegrapher_core::power_reserve::cycle::Cycle;
        use timegrapher_core::session::Position as Core;
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.first_turn = Some(Position::CrownLeft);
        assert_eq!(
            info_lines_in(&t, "", &[], PositionNames::HourDown)[0],
            "Waiting for the stand to turn the watch to 12 Down: the run begins there."
        );
        t.first_turn = None;
        t.cycle = Cycle::start(&Core::ALL, 20.0, 60.0, 0.0);
        let lines = info_lines_in(&t, "", &[], PositionNames::HourDown);
        assert!(
            lines[0].starts_with("Running in Dial Up (DU). "),
            "{}",
            lines[0]
        );
        assert_eq!(
            lines[1],
            "The stand turns the watch through DU DD 3 Down 12 Down 9 Down 6 Down, 1 min in each after a 20 s \
             settle."
        );
        t.cycle.as_mut().unwrap().lost(30.0);
        assert!(info_lines_in(&t, "", &[], PositionNames::Crown)[0]
            .starts_with("Running in no named position, where the stand stopped turning it. "));
        // Ended, as kept and opened: the run in the positions visited,
        // then the cycle and where the watch stopped (Vernon 274).
        let mut ended = finished_run(3);
        let mut r = ended.results.take().unwrap();
        let mut c = Cycle::start(&[Core::CH, Core::H9], 20.0, 60.0, 0.0).unwrap();
        c.turned(80.0, 83.0);
        r.ending = Ending::Stopped;
        r.last_beat_s = 100.0;
        c.keep(&mut r);
        ended.results = Some(r);
        let lines = info_lines_in(&ended, "", &[], PositionNames::HourDown);
        assert_eq!(
            lines[0],
            "Power reserve 31 s in DU 3 Down. No beat heard for 10 min. The run is from the first \
             beat heard to the last, in true time."
        );
        assert_eq!(
            lines[1],
            "The stand turned the watch, 1 min in each position after a 20 s settle. The watch \
             stopped in 3 Down."
        );
    }
}
