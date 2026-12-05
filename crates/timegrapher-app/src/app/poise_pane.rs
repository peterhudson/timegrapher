//! The Dynamic Poise pane (#1474, Hugh's spec of 12 Nov): the guided test
//! through the eight upright stops, its table, and the rate by the hour
//! at the top drawn as a plot or round a dial, with core's words on the
//! wave and the heavy spot over it. Every figure and word is core's
//! ([`timegrapher_core::poise`]); this lays them out.

use super::*;
use crate::fact_box::{FactBox, FACT_INSET};
use crate::theme::ON_TEAL;
use timegrapher_core::chart_scale;
use timegrapher_core::poise::{self, PoiseFit};
use timegrapher_core::poise_case;
use timegrapher_core::poise_picture;
use timegrapher_core::position_names::hour_short_in;

#[path = "poise_balance.rs"]
mod poise_balance;
#[path = "poise_compare.rs"]
mod poise_compare;
pub(super) use poise_balance::TrialState;
use poise_balance::{BalanceAction, BalanceIn};
pub(super) use poise_compare::CompareState;
use poise_compare::Compared;

/// How the pane draws the rate by the hour at the top: along a line, or
/// round a watch face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoiseView {
    Plot,
    Dial,
    /// The balance seen from the back, with Heavy and Light (#2672).
    Balance,
}

/// The views on at first: the Plot, as the pane showed before the views
/// became toggles (#1729), and the Balance (Hugh's spec on #2672).
pub const POISE_VIEWS: [bool; 3] = [true, false, true];

/// The picture's height, points, and the width below which it goes over
/// the table rather than beside it (Hugh, #1499).
const PICTURE_H: f32 = 300.0;
const PICTURE_MIN_W: f32 = 320.0;
/// The plot's height to its width at most, as in Hugh's spec.
const PLOT_ASPECT: f32 = 0.5;
/// The pane width the Info panel needs to sit beside the rest.
const INFO_BESIDE_W: f32 = 1100.0;
/// A point's radius, and its ± bar's width.
const DOT_R: f32 = 4.2;
/// The ring round the hovered stop's point, as the Positions Test's
/// (#2175).
const RING_R: f32 = DOT_R + 3.0;
const BAR_W: f32 = theme::PM_BAR_W;
/// The picture's margins: left for the rate's numbers, bottom for the
/// hours and their name, top for the fastest hour's label.
const LEFT: f32 = 46.0;
const RIGHT: f32 = 14.0;
const TOP: f32 = 30.0;
const BOTTOM: f32 = 36.0;
/// The drawn wave's step, points along the plot's width.
const CURVE_PX: f32 = 4.0;
/// The steps the drawn wave is cut into round the dial.
const DIAL_STEPS: f32 = 120.0;
/// How far a line leans, as a share of its length across, before a
/// label at its end is set off that way rather than centred.
const LEAN: f32 = 0.3;
/// The key's line length, points, and the room round a backed label.
const KEY_LINE: f32 = 14.0;
const BACKING: f32 = 2.0;
/// The plot's dotted Mean line: its dashes and gaps, points.
const DASH: f32 = 3.0;
/// The fuller test's dashed wave: its dashes and gaps, points (#2672).
const WAVE_DASH: f32 = 6.0;
const WAVE_GAP: f32 = 4.0;
/// A small label's height, points: a ring's rate this near the mean's
/// name is left out.
const LABEL_H: f32 = 14.0;
/// How far out past the outer ring the hours' names sit, points.
const HOUR_OUT: f32 = 14.0;

/// The upright stops round the face, 45° apart, and the step between.
fn hours() -> (usize, f64) {
    let n = core_session::Position::UPRIGHT.len();
    (n, 360.0 / n as f64)
}

/// The bearing halfway from the stop at `deg` to the next, degrees from
/// 12H: where the dial's ring numbers (by 12H) and the mean ring's name
/// (by 6H) sit, so no point sits on them (Hugh, #1499).
fn between(deg: f64) -> f64 {
    deg + hours().1 / 2.0
}

/// What the picture draws: each position measured (angle, rate, ±) and
/// core's fit once there is one.
struct Picture<'a> {
    points: Vec<(f64, f64, Option<f64>)>,
    fit: Option<&'a PoiseFit>,
    /// The table's Mean and its name, drawn with the wave.
    mean: Option<(f64, String)>,
    /// The facts box on the picture once there is a fit: the heavy spot
    /// (Hugh on #1537).
    facts: Option<FactBox>,
    /// The test set against this one, drawn at the same scale (#2672),
    /// and whether this one is the fuller, drawn hollow and dashed.
    other: Option<Wave<'a>>,
    this_hollow: bool,
    /// The stop hovered in the table or the picture, ringed (#2175).
    hover: Option<Stop>,
    /// The outer ring's radius the Dial and the Balance share, so both
    /// cases are drawn at one size (Hugh 129 on #2967); none: as large as
    /// fits.
    ring: Option<f32>,
}

/// A stop of the test: core's position, upright.
type Stop = timegrapher_core::session::Position;

/// The stop drawn at `deg` round from 12H: core's upright position whose
/// top is there.
fn stop_at(deg: f64) -> Option<Stop> {
    let deg = deg.rem_euclid(360.0);
    Stop::UPRIGHT.into_iter().find(|p| p.top_deg() == Some(deg))
}

/// Where the picture keeps the stop under the pointer this frame.
fn picture_hover_id() -> egui::Id {
    egui::Id::new("poise picture hover")
}

/// One wave as drawn: its points, fit and mean, and whether hollow and
/// dashed.
type DrawnWave<'a> = (
    &'a [(f64, f64, Option<f64>)],
    Option<&'a PoiseFit>,
    Option<&'a (f64, String)>,
    bool,
);

/// One test's points, fit and mean, as the picture draws a second test.
struct Wave<'a> {
    points: Vec<(f64, f64, Option<f64>)>,
    fit: Option<&'a PoiseFit>,
    mean: Option<(f64, String)>,
}

/// The test set against the one on show, for the picture: its readings,
/// fit and mean, and core's answer on the two.
struct Second<'a> {
    readings: &'a [timegrapher_core::session::Reading],
    fit: Option<PoiseFit>,
    mean: Option<(f64, String)>,
    compared: &'a Compared,
}

impl Picture<'_> {
    /// Each wave drawn, this test's first: its points, fit and mean,
    /// and whether it is drawn hollow and dashed.
    fn waves(&self) -> Vec<DrawnWave<'_>> {
        let mut w = vec![(
            self.points.as_slice(),
            self.fit,
            self.mean.as_ref(),
            self.this_hollow,
        )];
        if let Some(o) = &self.other {
            w.push((
                o.points.as_slice(),
                o.fit,
                o.mean.as_ref(),
                !self.this_hollow,
            ));
        }
        w
    }

    /// Every point drawn, both tests', for what keeps clear of them.
    fn all_points(&self) -> Vec<(f64, f64, Option<f64>)> {
        let mut p = self.points.clone();
        if let Some(o) = &self.other {
            p.extend_from_slice(&o.points);
        }
        p
    }
}

impl TimegrapherApp {
    /// The Dynamic Poise test, if that is the guided test on the Bench.
    pub(super) fn poise_test(&self) -> Option<&guided::Test> {
        self.bench
            .test
            .guided
            .as_ref()
            .filter(|t| t.kind == guided::Kind::Poise)
    }

    /// View's toggles: Plot, Dial and Balance, each on or off.
    fn poise_view_toggles(&mut self, ui: &mut egui::Ui) {
        theme::keep_next(ui);
        let (field, plot, dial) = view_hints(super::position::names(ui.ctx()));
        theme::tool_field(ui, "View", field, |ui| {
            for (i, (name, hint)) in [
                ("Plot", plot),
                ("Dial", dial.as_str()),
                (
                    "Balance",
                    "The balance at rest seen from the back, with Heavy and Light where \
                         the heavy spot is named, and the watch's balance and screws",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let mut on = self.bench.panes_view.poise_views.0[i];
                if theme::toggle(ui, name, &mut on)
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.bench.panes_view.poise_views.0[i] =
                        !self.bench.panes_view.poise_views.0[i];
                }
            }
        });
    }

    /// The balance's controls after View, while the Balance view is on
    /// and the test on show has a watch (Hugh 129 on #2967, option A):
    /// Balance, the count of its screws, and Record Trial….
    fn poise_balance_tools(&mut self, ui: &mut egui::Ui) {
        if !self.bench.panes_view.poise_views.0[2] {
            return;
        }
        let readings = match self.poise_test() {
            Some(t) => t.readings_so_far().to_vec(),
            None => self.poise_kept(ui.ctx()).unwrap_or_default(),
        };
        let heavy = heavy_deg(guided::poise_fit(&readings).as_ref());
        let input = self.poise_balance_in(ui.ctx(), &readings, heavy);
        if input.balance.is_none() {
            return;
        }
        theme::bar_gap(ui);
        if let Some(a) = poise_balance::balance_tools(ui, &input) {
            self.apply_balance_action(a, heavy);
        }
    }

    /// The pane's toolbar: View first (Hugh's spec), then the balance's
    /// controls while the Balance shows (Hugh 129 on #2967), New Test or
    /// Cancel Test while none runs, the Settle and Each Position the
    /// Positions Test shares, Save as Text… and Copy.
    pub(super) fn poise_settings(&mut self, ui: &mut egui::Ui) {
        self.poise_view_toggles(ui);
        self.poise_balance_tools(ui);
        theme::bar_gap(ui);
        let running = self.guided_running();
        if !running {
            if self.ready_test() == Some(NewTake::Poise) {
                if theme::tool_word_button(
                    ui,
                    Icon::Back,
                    "Cancel Test",
                    "Leave the test set up, with nothing started or kept",
                    false,
                    None,
                ) {
                    self.leave_ready_test();
                }
            } else if theme::tool_word_button(
                ui,
                Icon::Listen,
                "New Test",
                &poise_new_test_hint(self.position_names),
                true,
                None,
            ) {
                self.new_take(NewTake::Poise, false);
            }
            theme::bar_gap(ui);
        }
        if self.open_watch().is_some() {
            self.poise_wind_and_compare(ui, running);
            theme::bar_gap(ui);
        }
        self.positions_lengths(ui, running, ("Each Position", guided::Kind::Poise));
        theme::bar_gap(ui);
        // The rows the table shows: the test's, else a reopened take's.
        let kept = self.poise_kept(ui.ctx());
        let nothing = match self.poise_test() {
            Some(t) => t.readings_so_far().is_empty(),
            None => kept.is_none(),
        }
        .then_some("Nothing measured yet");
        if theme::tool_button(
            ui,
            Icon::SaveTable,
            "Save as Text…",
            "Save the watch, how it was read, the table, the fit and the notes under it as a \
             plain-text report to keep, print or send",
            nothing,
        ) {
            let about = self.guided_about();
            self.save_test_text(&about, guided::Kind::Poise, None, kept.as_deref());
        }
        if theme::tool_word_button(
            ui,
            Icon::Copy,
            "Copy",
            "Copy the watch, its calibre, the table with tabs between the columns, and the \
             fit in words, to paste into a spreadsheet or a message",
            false,
            nothing,
        ) {
            let about = self.guided_about();
            let text = match (self.poise_test(), kept) {
                (Some(t), _) => Some(guided::export_text(t, &about, '\t')),
                (None, Some(k)) => Some(guided::kept_rows_text(
                    &k,
                    guided::Kind::Poise,
                    &about,
                    '\t',
                )),
                _ => None,
            };
            if let Some(text) = text {
                ui.ctx().copy_text(text);
                self.info_msg("Copied the Dynamic Poise table".to_string());
            }
        }
    }

    /// No test on the Bench: the take's own upright stops, read again
    /// as the Positions pane reads its six, so a saved test's results
    /// come back when its take is opened (#1619). The table and Copy
    /// both read these (#1657).
    pub(super) fn poise_kept(
        &self,
        ctx: &egui::Context,
    ) -> Option<Vec<timegrapher_core::session::Reading>> {
        if self.bench.test.guided.is_some() {
            return None;
        }
        self.free_table_shown(ctx)
            .map(|t| t.upright.0)
            .filter(|k| !k.is_empty())
    }

    /// With no test on the Bench, the take's upright stops marked under
    /// 10 s, too short to read: each label and duration.
    fn poise_short(&self, ctx: &egui::Context) -> Vec<(String, f64)> {
        if self.bench.test.guided.is_some() {
            return Vec::new();
        }
        self.free_table_shown(ctx)
            .map(|t| t.short)
            .unwrap_or_default()
    }

    /// The pane's toolbar, with the Info toggle pinned at its right.
    pub(super) fn poise_tools(&mut self, ui: &mut egui::Ui, title: &str) {
        let mut info = self.bench.panes_view.poise_info;
        let hint = "Info: the fit in full, the twice-round check, and why near 220° the heavy \
                    spot is not stated";
        theme::pane_toolbar_info(ui, title, &help::DYNAMIC_POISE, (&mut info, hint), |ui| {
            self.poise_settings(ui);
            self.export_button(ui, Pane::DynamicPoise);
        });
        self.bench.panes_view.poise_info = info;
    }

    /// The pane: the banner while the test runs, then the table and the
    /// picture with core's words over it, and the Info panel.
    pub(super) fn poise_pane(&mut self, ui: &mut egui::Ui) {
        // Where Keep This Test? keeps clear of, as the Positions Test's.
        if self.poise_test().is_some() {
            self.bench.panes_view.results_rects[0] = Some(ui.max_rect());
        }
        let now = self.bench.recording.live.as_ref().map(|l| l.duration_s());
        let phase = match (self.bench.test.guided.as_mut(), now) {
            (Some(t), Some(now)) if t.kind == guided::Kind::Poise => Some(t.tick(now)),
            _ => None,
        };
        let phase = self.shown_phase(phase);
        self.note_worked_on(ui.ctx(), phase);
        let live = match phase {
            Some(guided::Phase::Measuring(_)) => self.guided_live(ui.ctx()),
            _ => None,
        };
        // Before the first stop is in, the amplitude so far, so a watch
        // near 220° can be let down before the run (Hugh's spec).
        let amp_now = self
            .poise_test()
            .filter(|t| t.step == 0 && t.readings_so_far().is_empty())
            .and_then(|_| self.card_reading())
            .filter(|r| readouts::heard(Some(r)))
            .and_then(|r| {
                Some(poise::amplitude_now_text(
                    r.amplitude_deg?,
                    r.amplitude_error_deg,
                ))
            });
        let kept = self.poise_kept(ui.ctx());
        let short = self.poise_short(ui.ctx());
        // The test set against the one on show, read as needed (#2672).
        let other = self.poise_other(ui.ctx());
        let compared = {
            let readings = match self.poise_test() {
                Some(t) => t.readings_so_far(),
                None => kept.as_deref().unwrap_or_default(),
            };
            let wind_h = self.poise_wind_h(self.poise_take().as_deref());
            poise_compare::compared(readings, (wind_h, self.poise_marked()), other)
        };
        let info = self.bench.panes_view.poise_info;
        let view = self.bench.panes_view.poise_views.0;
        let settle = (self.session.settle_len(), self.bench.test.guided_measure_s);
        // The Balance view, worked out only while it shows (#1830).
        let balance = view[2].then(|| {
            let readings = match self.poise_test() {
                Some(t) => t.readings_so_far().to_vec(),
                None => kept.clone().unwrap_or_default(),
            };
            let heavy = heavy_deg(guided::poise_fit(&readings).as_ref());
            (self.poise_balance_in(ui.ctx(), &readings, heavy), heavy)
        });
        let (action, pressed) = poise_body(
            ui,
            (self.poise_test(), phase, live.as_ref()),
            (
                kept.as_deref(),
                &short,
                self.bench.test.guided.is_none() && !self.running(),
            ),
            amp_now.as_deref(),
            (view, info, balance.as_ref().map(|b| &b.0)),
            (
                settle,
                compared.as_ref(),
                self.ready_test() == Some(NewTake::Poise),
            ),
        );
        if let (Some(action), Some(now)) = (action, now) {
            self.apply_guided_action(action, now);
        }
        if let (Some(p), Some((_, heavy))) = (pressed, &balance) {
            self.apply_balance_action(p, *heavy);
        }
        self.trial_dialog(ui.ctx());
    }
}

/// A take's stops with no test on the Bench: those read, those marked
/// under 10 s (label, duration), and whether it is done.
type Kept<'a> = (
    Option<&'a [timegrapher_core::session::Reading]>,
    &'a [(String, f64)],
    bool,
);

/// The pane's body under its toolbar; what a banner button asked for.
fn poise_body(
    ui: &mut egui::Ui,
    (test, phase, live): (
        Option<&guided::Test>,
        Option<guided::Phase>,
        Option<&guided::FreeCell>,
    ),
    (kept, short, done): Kept<'_>,
    amp_now: Option<&str>,
    (view, info, balance): ([bool; 3], bool, Option<&BalanceIn>),
    ((settle_s, measure_s), compared, ready): ((f64, f64), Option<&Compared>, bool),
) -> (Option<guided::Action>, Option<BalanceAction>) {
    let readings = match test {
        Some(t) => t.readings_so_far(),
        None => kept.unwrap_or_default(),
    };
    let fit = guided::poise_fit(readings);
    let mean = guided::poise_mean(readings);
    let bottom = ui.available_rect_before_wrap().bottom();
    let layout = test_body::Layout {
        table_ws: guided::poise_table_ws(ui, readings, live),
        result_min_w: PICTURE_MIN_W,
        info_beside_w: INFO_BESIDE_W,
        rule_h: PICTURE_H,
        top: false,
        // With every view off, core's words go under the table (#1863).
        under: !view.contains(&true),
    };
    // A take that is done (no test on the Bench and no sound coming in,
    // Trevor on #1622): no more stops will come.
    let measured = readings
        .iter()
        .filter(|r| poise::point(r.position, &r.measurement).is_some())
        .count();
    let unfitted = poise::unfitted_text(measured, done);
    let pressed = std::cell::Cell::new(None);
    // The other test's fit and mean, where one is set against this.
    let second = compared.map(|c| Second {
        readings: &c.other.readings,
        fit: guided::poise_fit(&c.other.readings),
        mean: guided::poise_mean(&c.other.readings),
        compared: c,
    });
    // With every view off and the about text in the table's place, nothing
    // under it: the about text already says when the wave is fitted (Hugh
    // 113 on #2858).
    let about_only = layout.under && test.is_none() && kept.is_none() && compared.is_none();
    let picture = |ui: &mut egui::Ui| {
        if about_only {
            return;
        }
        let p = picture_block(
            ui,
            (readings, fit.as_ref(), &mean),
            (view, &unfitted, balance),
            (bottom, second.as_ref()),
        );
        pressed.set(p.or(pressed.get()));
    };
    // Core's notes in the position names chosen (#1994).
    let names = super::position::names(ui.ctx());
    let mut notes: Vec<String> = guided::poise_table_notes(readings)
        .iter()
        .map(|n| names.rename(n))
        .collect();
    let mut lead = lead_notes(
        names,
        compared.map(|c| &c.comparison),
        balance.and_then(|b| b.correction.as_ref()),
    );
    lead.append(&mut notes);
    let notes = lead;
    let info_part = |ui: &mut egui::Ui| info_panel(ui, (fit.as_ref(), &unfitted), &notes);
    let kept_table = |ui: &mut egui::Ui| guided::poise_table(ui, readings, short);
    let two_table = |ui: &mut egui::Ui| {
        if let Some(c) = compared {
            poise_compare::compare_table(ui, c.low_high(readings));
        }
    };
    // The stop hovered: the table's row under the pointer, else the
    // picture's (#2175), kept for the next frame's drawing.
    let ids = guided::poise_hover_ids();
    crate::position_lanes::no_row_hovered::<Stop>(ui, ids.1);
    ui.data_mut(|d| d.insert_temp(picture_hover_id(), None::<Stop>));
    let action = test_body::test_body(
        ui,
        ("poise pane", &layout),
        (test, phase, live, amp_now),
        info,
        &test_body::Parts {
            about: about_text_in(settle_s, measure_s, ready, names),
            table: compared.map(|_| &two_table as &dyn Fn(&mut egui::Ui)),
            kept: kept
                .is_some()
                .then_some(&kept_table as &dyn Fn(&mut egui::Ui)),
            result: &picture,
            info: &info_part,
        },
    );
    let picture = ui.data(|d| d.get_temp::<Option<Stop>>(picture_hover_id()).flatten());
    crate::position_lanes::keep_hovered(ui, ids, picture);
    (action, pressed.get())
}

/// The heavy spot's rows: core's heavy spot, then, where a trial is set
/// against this test, core's one line on it in a row of its own, so a
/// long answer never runs past the pane (Hugh 79, Walter 96 on
/// #2690).
fn facts_rows(heavy: (String, String), still: Option<&str>) -> Vec<(String, String)> {
    std::iter::once(heavy)
        .chain(still.map(|s| ("Trial".to_string(), s.to_string())))
        .collect()
}

/// Info's first notes, in the position names chosen (#2940): core's whole
/// answer on the trial first, under the fit (Hugh's spec), then its whole
/// answer on the two tests (spec 2.3).
fn lead_notes(
    names: super::position::Names,
    comparison: Option<&timegrapher_core::poise_compare::Comparison>,
    correction: Option<&timegrapher_core::poise_correction::Correction>,
) -> Vec<String> {
    correction
        .map(|c| names.poise_text(&c.text))
        .into_iter()
        .chain(comparison.map(|c| screen(&names.poise_text(&c.text))))
        .collect()
}

/// Core's two rows on two tests ([`Comparison::heavy_rows`]), the
/// heavy spot's place in the position names chosen: "6H at the top, …",
/// or "12 Down (12D), …" in Hour Down (#2940).
///
/// [`Comparison::heavy_rows`]: timegrapher_core::poise_compare::Comparison::heavy_rows
fn compare_rows(
    comparison: &timegrapher_core::poise_compare::Comparison,
    names: super::position::Names,
) -> [(String, String); 2] {
    let [(name, place), answer] = comparison.heavy_rows();
    [(name, names.poise_text(&place)), answer]
}

/// With two tests, core's two rows, the place then the answer (spec 2.3,
/// Hugh 79 on #2721), with any trial's line, over the pictures: two waves
/// leave no corner of the plot clear (Walter 99 on #2721). They take the
/// one test's facts rows' place (Hugh 129 on #2967), the place named as
/// the positions are (#2940).
fn compare_fact_rows(
    s: &Second<'_>,
    still: Option<&str>,
    names: super::position::Names,
) -> Vec<(String, String)> {
    let [place, answer] = compare_rows(&s.compared.comparison, names);
    let mut rows = facts_rows(place, still);
    rows.insert(1, answer);
    rows
}

/// The heavy spot's name, the hour at the top when it hangs lowest,
/// degrees, where the fit names one.
fn heavy_deg(fit: Option<&PoiseFit>) -> Option<f64> {
    fit?.heavy_spot.as_ref().map(|h| h.peak_deg.value)
}

/// Each of the three views, Plot, Dial then Balance (#1729, #2672).
const VIEWS: [PoiseView; 3] = [PoiseView::Plot, PoiseView::Dial, PoiseView::Balance];

/// The picture with core's words over it, in the room left above
/// `bottom`: the views `shown`, side by side with the Dial and the
/// Balance square where more than one is on and there is room, else one
/// over the other; what a press on the Balance asked for.
fn picture_block(
    ui: &mut egui::Ui,
    (readings, fit, mean): (
        &[timegrapher_core::session::Reading],
        Option<&PoiseFit>,
        &Option<(f64, String)>,
    ),
    (shown, unfitted, balance): ([bool; 3], &str, Option<&BalanceIn>),
    (bottom, second): (f32, Option<&Second<'_>>),
) -> Option<BalanceAction> {
    // Core's one line on the trial in the heavy spot's row, whatever
    // the answer (Hugh 79 on #2690); the sentence is in Info and the
    // Balance's hover.
    let still = balance
        .and_then(|b| b.correction.as_ref())
        .map(|c| super::position::names(ui.ctx()).poise_text(&c.short_text));
    words_block(ui, (fit, unfitted), second, still.as_deref());
    let hover = ui.data(|d| {
        d.get_temp::<Option<Stop>>(guided::poise_hover_ids().0)
            .flatten()
    });
    let pic = |ring: Option<f32>| Picture {
        points: poise_picture::points(readings),
        fit,
        mean: mean.clone(),
        facts: None,
        other: second.map(|s| Wave {
            points: poise_picture::points(s.readings),
            fit: s.fit.as_ref(),
            mean: s.mean.clone(),
        }),
        this_hollow: second.is_some_and(|s| s.compared.this_full),
        hover,
        ring,
    };
    let heavy = heavy_deg(fit);
    let mut pressed = None;
    // The stop under the pointer on the plot or the dial.
    let mut under = None;
    let mut draw = |ui: &mut egui::Ui, view: PoiseView, rect: egui::Rect, ring: Option<f32>| match (
        view, balance,
    ) {
        (PoiseView::Plot, _) => under = draw_plot(ui, rect, &pic(ring)).or(under),
        (PoiseView::Dial, _) => under = draw_dial(ui, rect, &pic(ring)).or(under),
        (PoiseView::Balance, Some(b)) => {
            let at = (rect, ring);
            pressed = poise_balance::balance_view(ui, at, b, heavy).or(pressed);
        }
        (PoiseView::Balance, None) => {}
    };
    let views: Vec<PoiseView> = VIEWS
        .into_iter()
        .zip(shown)
        .filter_map(|(v, on)| on.then_some(v))
        .collect();
    let w = ui.available_width().max(PICTURE_MIN_W);
    let gap = test_body::GAP;
    let n = views.len() as f32;
    // Each picture's caption over it, on one line where they stand side
    // by side (Hugh 129 on #2967): the Plot keeps its key in itself.
    let captioned = views.iter().any(|v| caption(*v).is_some());
    if views.len() > 1 && w >= n * PICTURE_MIN_W + (n - 1.0) * gap {
        // The caption line and the gap under it come out of the room.
        let line_h = if captioned {
            CAPTION_H + ui.spacing().item_spacing.y
        } else {
            0.0
        };
        let room = picture_room(ui, bottom) - line_h;
        // The Dial and the Balance square, the Plot the rest of the width
        // and their height (Hugh on #1794).
        let d = ((w - (n - 1.0) * gap) / n).min(room).max(PICTURE_H);
        let squares = views.iter().filter(|v| **v != PoiseView::Plot).count() as f32;
        let plot_w = w - (n - 1.0) * gap - squares * d;
        let line = captioned.then(|| {
            ui.allocate_exact_size(Vec2::new(w, CAPTION_H), egui::Sense::hover())
                .0
        });
        let square = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(d));
        let ring = one_ring(&views, square);
        ui.horizontal_top(|ui| {
            for (i, &view) in views.iter().enumerate() {
                if i > 0 {
                    ui.add_space(gap - ui.spacing().item_spacing.x);
                }
                let size = match view {
                    PoiseView::Plot => Vec2::new(plot_w, d),
                    _ => Vec2::splat(d),
                };
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                if let (Some(line), Some(c)) = (line, caption(view)) {
                    caption_over(ui, egui::pos2(rect.center().x, line.center().y), c);
                }
                draw(ui, view, rect, ring);
            }
        });
        ui.data_mut(|d| d.insert_temp(picture_hover_id(), under));
        return pressed;
    }
    let captions = views.iter().filter(|v| caption(**v).is_some()).count() as f32;
    let room = picture_room(ui, bottom) - captions * (CAPTION_H + ui.spacing().item_spacing.y);
    let share = room / n.max(1.0);
    let (sized, ring) = stacked(&views, w, share);
    for (view, size) in sized {
        if let Some(c) = caption(view) {
            let (line, _) = ui.allocate_exact_size(Vec2::new(w, CAPTION_H), egui::Sense::hover());
            caption_over(ui, line.center(), c);
        }
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        draw(ui, view, rect, ring);
    }
    ui.data_mut(|d| d.insert_temp(picture_hover_id(), under));
    pressed
}

/// The words over the pictures, on one left edge (Hugh 129 on #2967):
/// the headline level with the table's header, the grey amplitude line
/// where shown, then the facts rows, with any trial's line `still`.
fn words_block(
    ui: &mut egui::Ui,
    (fit, unfitted): (Option<&PoiseFit>, &str),
    second: Option<&Second<'_>>,
    still: Option<&str>,
) {
    // The headline's top level with the table's header beside it (Hugh
    // 129 on #2967).
    ui.add_space(guided::head_text_top(ui));
    match second {
        Some(s) => two_words(ui, fit, s, unfitted),
        None => words(ui, fit, unfitted),
    }
    // The facts rows under the words, on their left edge, in every view
    // (Hugh 129 on #2967): with two tests core's two rows, else the
    // heavy spot's once there is a fit; a row's room kept from the start.
    // The places named as the positions are (#2940).
    let names = super::position::names(ui.ctx());
    let rows = match (second, fit) {
        (Some(s), _) => compare_fact_rows(s, still, names),
        (None, Some(f)) => {
            let (row, value) = f.heavy_spot_row();
            facts_rows((row, names.poise_text(&value)), still)
        }
        (None, None) => Vec::new(),
    };
    facts_lines(ui, &rows);
}

/// One over the other, each view's room `w` wide in its `share` of the
/// height, and the one ring the Dial and the Balance share in theirs.
fn stacked(views: &[PoiseView], w: f32, share: f32) -> (Vec<(PoiseView, Vec2)>, Option<f32>) {
    let sized: Vec<(PoiseView, Vec2)> = views
        .iter()
        .map(|&view| {
            // The room left in the pane, never under PICTURE_H; the dial
            // and the balance never taller than wide, the plot half as
            // tall.
            let tallest = match view {
                PoiseView::Plot => w * PLOT_ASPECT,
                _ => w,
            };
            (view, Vec2::new(w, share.min(tallest).max(PICTURE_H)))
        })
        .collect();
    let ring = sized
        .iter()
        .filter_map(|&(v, size)| one_ring(&[v], egui::Rect::from_min_size(egui::Pos2::ZERO, size)))
        .reduce(f32::min);
    (sized, ring)
}

/// The caption line's height over the pictures, points.
const CAPTION_H: f32 = 18.0;
/// The captions' type size, points (Hugh 129 on #2967).
const CAPTION_SIZE: f32 = 11.0;

/// A picture's caption over it, centred on it (Hugh 129 on #2967): the
/// Dial's key and the Balance's "Seen from the back". The Plot has none:
/// its key is in itself.
fn caption(view: PoiseView) -> Option<&'static str> {
    match view {
        PoiseView::Plot => None,
        PoiseView::Dial => Some(DIAL_KEY),
        PoiseView::Balance => Some(poise_balance::TITLE),
    }
}

/// `text` centred `at`, in the captions' grey.
fn caption_over(ui: &egui::Ui, at: egui::Pos2, text: &str) {
    ui.painter().text(
        at,
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(CAPTION_SIZE),
        theme::pal(ui).text_secondary,
    );
}

/// The one outer ring the Dial and the Balance among `views` share in a
/// `rect` each: the smaller of the two each would fit, so both cases are
/// drawn at one size (Hugh 129 on #2967). None with only the Plot.
fn one_ring(views: &[PoiseView], rect: egui::Rect) -> Option<f32> {
    views
        .iter()
        .filter_map(|v| match v {
            PoiseView::Plot => None,
            PoiseView::Dial => Some(dial_ring(rect)),
            PoiseView::Balance => Some(poise_balance::ring_in(rect)),
        })
        .reduce(f32::min)
}

/// The facts rows over the pictures (Hugh 129 on #2967): each name in
/// grey then its value, on the words' left edge, a row's room kept even
/// with none, so nothing moves when the heavy spot comes in.
fn facts_lines(ui: &mut egui::Ui, rows: &[(String, String)]) {
    let pal = theme::pal(ui);
    let font = egui::FontId::proportional(crate::fact_box::FACT_SIZE);
    let w = ui.available_width();
    let painter = ui.painter().clone();
    let name_w = rows
        .iter()
        .map(|r| {
            painter
                .layout_no_wrap(r.0.clone(), font.clone(), pal.text)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let value_x = name_w + crate::fact_box::FACT_GAP;
    let laid: Vec<_> = rows
        .iter()
        .map(|(name, value)| {
            let value = painter.layout(
                value.clone(),
                font.clone(),
                pal.text,
                (w - value_x).max(PICTURE_MIN_W / 2.0),
            );
            (name, value)
        })
        .collect();
    let row_h = crate::fact_box::FACT_ROW;
    let h = laid
        .iter()
        .map(|(_, v)| v.size().y.max(row_h))
        .sum::<f32>()
        .max(row_h);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
    let mut top = rect.top();
    for (name, value) in laid {
        let line = value.size().y.max(row_h);
        painter.text(
            egui::pos2(rect.left(), top + row_h / 2.0),
            egui::Align2::LEFT_CENTER,
            name,
            font.clone(),
            pal.text_secondary,
        );
        let first = value.rows.first().map_or(row_h, |r| r.height());
        painter.galley(
            egui::pos2(rect.left() + value_x, top + (row_h - first) / 2.0),
            value,
            pal.text,
        );
        top += line;
    }
}

/// The room above `bottom` from where the picture starts, never under
/// [`PICTURE_H`], as if its scroll area were at its top: scrolled, the
/// cursor moves up, and the picture mustn't grow with it (#1777).
fn picture_room(ui: &egui::Ui, bottom: f32) -> f32 {
    // A scroll area clips a margin wider than what it shows.
    let shown_top = ui.clip_rect().top() + ui.visuals().clip_rect_margin;
    let scrolled = (shown_top - ui.max_rect().top()).max(0.0);
    (bottom - ui.cursor().top() - scrolled).max(PICTURE_H)
}

/// What the pane says before a test: how the test runs, led by the
/// button to press next: New Test, or Start Test on the Listen card once
/// a test is set up (#2184), as the Positions Test's. In Crown's names
/// ([`about_text_in`]).
#[cfg(test)]
fn about_text(settle_s: f64, measure_s: f64, ready: bool) -> String {
    about_text_in(settle_s, measure_s, ready, super::position::Names::Crown)
}

/// [`about_text`] with where the test begins and what each step names
/// as `names` names the positions: "from 9H at the top" and "which hour
/// to turn to the top", or in Hour Down, which has no H, "from 3 Down
/// (3D)" and "which position to turn the watch to" (#2940).
fn about_text_in(
    settle_s: f64,
    measure_s: f64,
    ready: bool,
    names: super::position::Names,
) -> String {
    let from = first_stop_in(names);
    let turn = match names {
        super::position::Names::HourDown => "which position to turn the watch to",
        _ => "which hour to turn to the top",
    };
    let lead = if ready {
        "Start Test, on the Listen card,"
    } else {
        "New Test"
    };
    format!(
        "{lead} leads you through the eight upright positions, 45° apart, from {from}, \
         turning the watch the same way round each time:\n\
         1. It says {turn}.\n\
         2. It lets the watch settle {settle}.\n\
         3. It measures it for {measure} and fills in its row.\n\
         The wave is fitted once {} positions are in. After the eighth the test ends by \
         itself and keeps the take.",
        poise::MIN_SHOWN,
        settle = timegrapher_core::figure_text::duration_text(settle_s),
        measure = timegrapher_core::figure_text::duration_text(measure_s),
    )
}

/// Core's words as the screen shows them: a figure's minus a true minus
/// sign (core `figure_text::figure_minus`), "−7.6 s/d", never "-7.6"
/// (#1960).
fn screen(words: &str) -> String {
    timegrapher_core::figure_text::figure_minus(words)
}

/// A Dynamic Poise line of core's as the screen shows it in the position
/// names chosen: [`screen`], with its hours named by core
/// `PositionNames::poise_text`, so Hour Down has no H (#2940).
fn screen_in(ui: &egui::Ui, words: &str) -> String {
    screen(&super::position::names(ui.ctx()).poise_text(words))
}

/// The title line over the picture (core's short sentence, measured
/// facts) and, where the amplitude is near 220°, a grey chip under it;
/// or core's words for a fit still to come, or one a take lacks. The heavy spot is in the
/// rows under it (Hugh 129 on #2967), and why it isn't stated and any caveat in Info
/// (Hugh on #1537). The room is kept from the start, so nothing moves
/// when they come.
fn words(ui: &mut egui::Ui, fit: Option<&PoiseFit>, unfitted: &str) {
    let pal = theme::pal(ui);
    let line_h = ui.text_style_height(&egui::TextStyle::Body);
    ui.allocate_ui(Vec2::new(ui.available_width(), 2.0 * line_h + 8.0), |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let Some(f) = fit else {
            ui.label(RichText::new(unfitted).color(pal.text_secondary));
            return;
        };
        ui.add(
            egui::Label::new(RichText::new(screen_in(ui, &f.short_text)).color(pal.text)).wrap(),
        );
        let band = matches!(f.withheld, Some(poise::Withheld::NullBand { .. }));
        if band {
            // The chip holds the band's fact.
            egui::Frame::new()
                .fill(pal.control)
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(10, 2))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(screen_in(ui, &f.heavy_spot_line()))
                                .small()
                                .color(pal.text),
                        )
                        .wrap(),
                    )
                    .on_hover_text(poise::null_band_note());
                });
        }
    });
}

/// Two tests' lines over the picture (spec 2.2): for each, low amplitude
/// first, its key (a filled point and solid line, or a hollow point and
/// dashed line) and core's line on its wave, or why it has none yet.
/// The room is kept, so nothing moves as the waves come.
fn two_words(ui: &mut egui::Ui, fit: Option<&PoiseFit>, second: &Second<'_>, unfitted: &str) {
    let pal = theme::pal(ui);
    let line_h = ui.text_style_height(&egui::TextStyle::Body);
    let measured = |r: &[timegrapher_core::session::Reading]| {
        r.iter()
            .filter(|r| poise::point(r.position, &r.measurement).is_some())
            .count()
    };
    let this = match fit {
        Some(f) => f.wave_line(),
        None => unfitted.to_string(),
    };
    let other = match &second.fit {
        Some(f) => f.wave_line(),
        None => poise::unfitted_text(measured(second.readings), true),
    };
    let lines = if second.compared.this_full {
        [(other, false), (this, true)]
    } else {
        [(this, false), (other, true)]
    };
    ui.allocate_ui(Vec2::new(ui.available_width(), 2.0 * line_h + 8.0), |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        for (text, hollow) in lines {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(KEY_LINE + 2.0 * DOT_R, line_h),
                    egui::Sense::hover(),
                );
                key_glyph(ui.painter(), rect, hollow, pal);
                ui.add(
                    egui::Label::new(RichText::new(screen_in(ui, &text)).color(pal.text)).wrap(),
                );
            });
        }
    });
}

/// A wave's key in `rect`: its line through its point, solid and filled,
/// or dashed and hollow.
fn key_glyph(painter: &egui::Painter, rect: egui::Rect, hollow: bool, pal: &theme::Palette) {
    let y = rect.center().y;
    let line = [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)];
    wave_line(painter, &line, hollow, pal);
    point_drawn(painter, rect.center(), None, hollow, pal);
}

/// A wave's line through `pts`, grey, solid or dashed.
fn wave_line(painter: &egui::Painter, pts: &[egui::Pos2], dashed: bool, pal: &theme::Palette) {
    let grey = egui::Stroke::new(1.5_f32, pal.text_secondary);
    if dashed {
        painter.extend(egui::Shape::dashed_line(pts, grey, WAVE_DASH, WAVE_GAP));
    } else {
        painter.add(egui::Shape::line(pts.to_vec(), grey));
    }
}

/// The Info panel: core's full sentence (the wave, its twice-round check,
/// the amplitude, the heavy spot or why it isn't stated, and its
/// caveats), the note on the band near 220°, which alone says why 219.5°
/// matters, then the table's `notes` (Hugh on #1537).
fn info_panel(ui: &mut egui::Ui, (fit, unfitted): (Option<&PoiseFit>, &str), notes: &[String]) {
    let pal = theme::pal(ui);
    ui.spacing_mut().item_spacing.y = 4.0;
    let text = |t: &str, c: egui::Color32| {
        egui::Label::new(RichText::new(t).small().color(c))
            .wrap()
            .selectable(true)
    };
    ui.label(theme::caption(poise_picture::TITLE).color(pal.text_secondary));
    match fit {
        Some(f) => {
            let words = screen_in(ui, &f.sentence_beside_note());
            ui.add(text(&words, pal.text))
        }
        None => ui.add(text(unfitted, pal.text_secondary)),
    };
    ui.add_space(6.0);
    ui.add(text(&poise::null_band_note(), pal.text_secondary));
    for n in notes {
        ui.add_space(6.0);
        ui.add(text(n, pal.text_secondary));
    }
}

/// The rate scale for the picture: round ends round every rate it holds.
fn rate_scale(pic: &Picture<'_>) -> (f64, f64, f64) {
    let tests: Vec<_> = pic.waves().into_iter().map(|w| (w.0, w.1)).collect();
    poise_picture::scale_of(&tests)
}

/// The plot: x the hour at the top, 12H to 12H, a mark every 45°; y the
/// rate. The points with their ±, then the wave and its fastest hour in
/// grey once core has fitted it. Gives the stop under the pointer: the
/// point nearest it along the hours.
fn draw_plot(ui: &egui::Ui, rect: egui::Rect, pic: &Picture<'_>) -> Option<Stop> {
    let pal = theme::pal(ui);
    let painter = ui.painter_at(rect);
    // The key in a row under the plot where it can't sit beside the facts
    // box in the plot's top (Hugh on #1964).
    let under = key_under(&painter, rect.width() - LEFT - RIGHT, pic, pal);
    let key_h = if under { KEY_ROW_H } else { 0.0 };
    let area = egui::Rect::from_min_max(
        rect.min + Vec2::new(LEFT, TOP),
        rect.max - Vec2::new(RIGHT, BOTTOM + key_h),
    );
    let (lo, hi, step) = rate_scale(pic);
    let x = |deg: f64| area.left() + (deg / 360.0) as f32 * area.width();
    let y = |r: f64| area.bottom() - ((r - lo) / (hi - lo)) as f32 * area.height();
    let small = egui::FontId::proportional(11.0);
    let grid = egui::Stroke::new(1.0_f32, pal.separator);
    let n = ((hi - lo) / step).round() as i64;
    for k in 0..=n {
        let v = lo + k as f64 * step;
        painter.hline(area.x_range(), y(v), grid);
        // No rate's numbers until there is a rate.
        if pic.points.is_empty() && pic.other.is_none() {
            continue;
        }
        painter.text(
            egui::pos2(area.left() - 6.0, y(v)),
            egui::Align2::RIGHT_CENTER,
            chart_scale::axis_number(v, step),
            small.clone(),
            pal.text_secondary,
        );
    }
    painter.text(
        egui::pos2(area.left() - 6.0, area.top() - 10.0),
        egui::Align2::RIGHT_BOTTOM,
        "s/d",
        small.clone(),
        pal.text_secondary,
    );
    plot_hours(ui, &painter, (area, &x), pal);
    painter.text(
        egui::pos2(area.center().x, rect.bottom() - 2.0 - key_h),
        egui::Align2::CENTER_BOTTOM,
        poise_picture::hour_axis_in(super::position::names(painter.ctx())),
        small.clone(),
        pal.text_secondary,
    );
    let wave = plot_waves(&painter, area, (&x, &y), pic, pal);
    let key = if under {
        let row =
            egui::Rect::from_x_y_ranges(area.x_range(), rect.bottom() - key_h..=rect.bottom());
        key_row(&painter, row, pic, pal);
        None
    } else {
        plot_key(&painter, area, pic, pal)
    };
    if let Some(facts) = &pic.facts {
        plot_facts(ui, &painter, (area, key), facts, (wave, (&x, &y), pic));
    }
    plot_points(&painter, (&x, &y), pic, pal);
    let pointer = ui.ctx().pointer_hover_pos()?;
    if !rect.contains(pointer) || !ui.clip_rect().contains(pointer) {
        return None;
    }
    pic.all_points()
        .iter()
        .flat_map(|&(deg, ..)| plot_degs(deg))
        .min_by(|a, b| {
            (x(*a) - pointer.x)
                .abs()
                .total_cmp(&(x(*b) - pointer.x).abs())
        })
        .and_then(stop_at)
}

/// The plot's hours along its foot and their lines up it; the stop
/// being worked on now lit (Hugh 129 on #2967), at both ends for 12H.
fn plot_hours(
    ui: &egui::Ui,
    painter: &egui::Painter,
    (area, x): (egui::Rect, &dyn Fn(f64) -> f32),
    pal: &theme::Palette,
) {
    let small = egui::FontId::proportional(11.0);
    let grid = egui::Stroke::new(1.0_f32, pal.separator);
    let lit = crate::position_lanes::now(ui.ctx()).and_then(Stop::top_deg);
    // The hours as the positions are named: "1H30", or "7:30D" (#2940).
    let names = super::position::names(ui.ctx());
    let (n_hours, hour_step) = hours();
    for i in 0..=n_hours {
        let deg = i as f64 * hour_step;
        let half = i % 2 == 1;
        let ink = if half {
            pal.text_tertiary
        } else {
            pal.text_secondary
        };
        let top = egui::pos2(x(deg), area.top());
        let bottom = egui::pos2(x(deg), area.bottom());
        if half {
            painter.extend(egui::Shape::dashed_line(&[top, bottom], grid, 2.0, 3.0));
        } else {
            painter.line_segment([top, bottom], grid);
        }
        let at = egui::pos2(x(deg), area.bottom() + 4.0);
        if lit == Some(deg.rem_euclid(360.0)) {
            let galley = painter.layout_no_wrap(hour_short_in(deg, names), small.clone(), ON_TEAL);
            let min = egui::Align2::CENTER_TOP.anchor_size(at, galley.size()).min;
            crate::position_lanes::lit_galley(painter, min, galley, pal);
        } else {
            painter.text(
                at,
                egui::Align2::CENTER_TOP,
                hour_short_in(deg, names),
                small.clone(),
                ink,
            );
        }
    }
}

/// Where along the plot a point at `deg` is drawn: 12H is at both ends.
fn plot_degs(deg: f64) -> Vec<f64> {
    if deg.rem_euclid(360.0) == 0.0 {
        vec![0.0, 360.0]
    } else {
        vec![deg]
    }
}

/// Each test's wave on the plot (two where one is set against this,
/// #2672), each with its own dotted Mean, named at its slowest hour; the
/// waves' points as drawn, for what keeps clear of them.
fn plot_waves(
    painter: &egui::Painter,
    area: egui::Rect,
    (x, y): Axes<'_>,
    pic: &Picture<'_>,
    pal: &theme::Palette,
) -> Vec<egui::Pos2> {
    let mut wave = Vec::new();
    // Each test's wave (two where one is set against this, #2672), each
    // with its own Mean; the fastest hour named only where there is one.
    let named = pic.other.is_none();
    for (_, fit, mean, hollow) in pic.waves() {
        let Some(f) = fit else {
            continue;
        };
        // The table's Mean, dotted across the plot under the wave, on a
        // whole pixel so its dashes show (Hugh, Walter, #1499).
        let mean = mean.map(|(m, name)| (y(*m).round() + 0.5, name));
        if let Some((my, _)) = mean {
            let line = [egui::pos2(area.left(), my), egui::pos2(area.right(), my)];
            let dotted = egui::Stroke::new(1.0_f32, pal.text_secondary);
            painter.extend(egui::Shape::dashed_line(&line, dotted, DASH, DASH));
        }
        wave.extend(plot_wave(painter, area, (x, y), f, (pal, hollow, named)));
        if let Some((my, name)) = mean {
            // Above the line at the slowest hour, where the wave is below
            // it (Hugh, #1499).
            backed(
                painter,
                egui::pos2(x(f.slowest().0), my - 3.0),
                egui::Align2::CENTER_BOTTOM,
                name,
                pal,
            );
        }
    }
    wave
}

/// The plot's x of an angle and y of a rate.
type Axes<'a> = (&'a dyn Fn(f64) -> f32, &'a dyn Fn(f64) -> f32);

/// The facts box on the plot (Hugh on #1537): in its top left, or in its
/// top right under the key where the wave or a point runs under the left
/// (guide section 11), clear of both; none where both would cover them.
fn plot_facts(
    ui: &egui::Ui,
    painter: &egui::Painter,
    (area, key): (egui::Rect, Option<egui::Rect>),
    facts: &FactBox,
    (mut trace, (x, y), pic): (Vec<egui::Pos2>, Axes<'_>, &Picture<'_>),
) {
    // Each point by its dot's edge and a dot's width more, so the box
    // keeps clear of the dot, not only its centre: a 12H point just left
    // of the box read as a bullet on its first line (#1963).
    let reach = 2.0 * DOT_R;
    let ring = [Vec2::ZERO, Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].map(|v| v * reach);
    for &(deg, r, se) in &pic.all_points() {
        let e = se.unwrap_or(0.0);
        for d in [deg, deg + 360.0 * f64::from(deg.rem_euclid(360.0) == 0.0)] {
            trace.extend([r - e, r + e].map(|v| egui::pos2(x(d), y(v))));
            let at = egui::pos2(x(d), y(r));
            trace.extend(ring.map(|v| at + v));
        }
    }
    let inset = Vec2::splat(FACT_INSET);
    let size = facts.size();
    let right = area.right() - FACT_INSET - size.x;
    let right_top = egui::pos2(right, key.map_or(area.top(), |k| k.bottom()) + FACT_INSET);
    let bottom = area.bottom() - FACT_INSET - size.y;
    let bottoms = [
        egui::pos2(area.left() + FACT_INSET, bottom),
        egui::pos2(right, bottom),
    ];
    facts.paint(
        ui,
        painter,
        (&[area.left_top() + inset, right_top], &bottoms),
        &trace,
    );
}

/// The measured points on the plot; 12H is at both ends, so its point is
/// drawn at each. The hovered stop's points are ringed (#2175).
fn plot_points(
    painter: &egui::Painter,
    (x, y): (&dyn Fn(f64) -> f32, &dyn Fn(f64) -> f32),
    pic: &Picture<'_>,
    pal: &theme::Palette,
) {
    for (points, _, _, hollow) in pic.waves() {
        for &(deg, r, se) in points {
            for d in plot_degs(deg) {
                let at = egui::pos2(x(d), y(r));
                point_drawn(painter, at, se.map(|e| y(r - e) - y(r)), hollow, pal);
                ring_hovered(painter, at, (deg, pic.hover), pal);
            }
        }
    }
}

/// The ring round a point at `deg` where it is the hovered stop's, as
/// the Positions Test rings its hovered position (#2175).
fn ring_hovered(
    painter: &egui::Painter,
    at: egui::Pos2,
    (deg, hover): (f64, Option<Stop>),
    pal: &theme::Palette,
) {
    if hover.is_some_and(|h| stop_at(deg) == Some(h)) {
        painter.circle_stroke(at, RING_R, egui::Stroke::new(1.5_f32, pal.text));
    }
}

/// The plot's key, inside its top right: the points, and the wave once
/// it is fitted; where it is.
fn plot_key(
    painter: &egui::Painter,
    area: egui::Rect,
    pic: &Picture<'_>,
    pal: &theme::Palette,
) -> Option<egui::Rect> {
    let rows = key_rows(pic);
    if rows.is_empty() {
        return None;
    }
    let row = 16.0;
    let w = key_text_w(painter, &rows, pal)
        .into_iter()
        .fold(0.0_f32, f32::max)
        + KEY_LINE
        + 6.0;
    let top_left = egui::pos2(area.right() - w - 8.0, area.top() + 6.0);
    let back =
        egui::Rect::from_min_size(top_left, Vec2::new(w, row * rows.len() as f32)).expand(4.0);
    painter.rect_filled(back, 4.0, pal.card);
    for (i, t) in rows.iter().enumerate() {
        let mid = top_left.y + row * (i as f32 + 0.5);
        key_entry(painter, egui::pos2(top_left.x, mid), (i, t), pal);
    }
    Some(back)
}

/// The key's entries: the points with their count, and the wave once
/// fitted; none before a point.
fn key_rows(pic: &Picture<'_>) -> Vec<String> {
    // Two tests: each wave's key is in its line over the picture.
    if pic.points.is_empty() || pic.other.is_some() {
        return Vec::new();
    }
    let mut rows = vec![poise_picture::points_key(pic.points.len())];
    if pic.fit.is_some() {
        rows.push(poise_picture::WAVE_KEY.to_string());
    }
    rows
}

/// Each key entry's words' width, points.
fn key_text_w(painter: &egui::Painter, rows: &[String], pal: &theme::Palette) -> Vec<f32> {
    let small = egui::FontId::proportional(11.0);
    rows.iter()
        .map(|t| {
            painter
                .layout_no_wrap(t.clone(), small.clone(), pal.text)
                .size()
                .x
        })
        .collect()
}

/// One key entry from `at`, the middle of its left: the point's dot for
/// the first, the wave's line for the second, then its words.
fn key_entry(painter: &egui::Painter, at: egui::Pos2, (i, t): (usize, &str), pal: &theme::Palette) {
    let x = |dx: f32| egui::pos2(at.x + dx, at.y);
    if i == 0 {
        painter.circle_filled(x(KEY_LINE / 2.0), DOT_R, pal.trace_rate);
    } else {
        painter.line_segment(
            [x(0.0), x(KEY_LINE)],
            egui::Stroke::new(1.5_f32, pal.text_secondary),
        );
    }
    painter.text(
        x(KEY_LINE + 6.0),
        egui::Align2::LEFT_CENTER,
        t,
        egui::FontId::proportional(11.0),
        pal.text,
    );
}

/// The height of the key's row under a plot too narrow for it beside
/// the facts box, points.
const KEY_ROW_H: f32 = 18.0;

/// The gap between the key's entries in its row under the plot, points.
const KEY_ROW_GAP: f32 = 16.0;

/// Whether the plot's key goes in a row under it: where a plot `w` wide
/// can't hold it beside the facts box, each in its own corner of the
/// plot's top with room between.
fn key_under(painter: &egui::Painter, w: f32, pic: &Picture<'_>, pal: &theme::Palette) -> bool {
    let (Some(facts), rows) = (&pic.facts, key_rows(pic)) else {
        return false;
    };
    if rows.is_empty() {
        return false;
    }
    let key_w = key_text_w(painter, &rows, pal)
        .into_iter()
        .fold(0.0_f32, f32::max)
        + KEY_LINE
        + 6.0
        + 8.0
        + 4.0;
    facts.size().x + 2.0 * FACT_INSET + key_w + FACT_INSET > w
}

/// The key in one row, centred in `row` under the plot.
fn key_row(painter: &egui::Painter, row: egui::Rect, pic: &Picture<'_>, pal: &theme::Palette) {
    let rows = key_rows(pic);
    let widths: Vec<f32> = key_text_w(painter, &rows, pal)
        .into_iter()
        .map(|w| w + KEY_LINE + 6.0)
        .collect();
    let total = widths.iter().sum::<f32>() + KEY_ROW_GAP * (widths.len().max(1) - 1) as f32;
    let mut x = row.center().x - total / 2.0;
    for (i, (t, w)) in rows.iter().zip(&widths).enumerate() {
        key_entry(painter, egui::pos2(x, row.center().y), (i, t), pal);
        x += w + KEY_ROW_GAP;
    }
}

/// Small text on the pane's background, so no line crosses it.
fn backed(
    painter: &egui::Painter,
    pos: egui::Pos2,
    align: egui::Align2,
    text: &str,
    pal: &theme::Palette,
) {
    let galley = painter.layout_no_wrap(
        text.to_string(),
        egui::FontId::proportional(11.0),
        pal.text_secondary,
    );
    // Slid along to stay whole inside the picture, as the Mean's name at
    // 12H, the slowest hour at the plot's edge, would be cut (#1729).
    let rect = align.anchor_size(pos, galley.size());
    let room = painter.clip_rect().shrink(BACKING);
    let slide = (room.left() - rect.left()).max(0.0) + (room.right() - rect.right()).min(0.0);
    let rect = rect.translate(Vec2::new(slide, 0.0));
    painter.rect_filled(rect.expand(BACKING), BACKING, pal.card);
    painter.galley(rect.min, galley, pal.text_secondary);
}

/// Core's fit on the plot: the wave in grey, and its fastest hour as an
/// upright line from the top, named, once the wave is clear of the noise;
/// the wave's points as drawn.
fn plot_wave(
    painter: &egui::Painter,
    area: egui::Rect,
    (x, y): (&dyn Fn(f64) -> f32, &dyn Fn(f64) -> f32),
    f: &PoiseFit,
    (pal, dashed, named): (&theme::Palette, bool, bool),
) -> Vec<egui::Pos2> {
    let small = egui::FontId::proportional(11.0);
    let mut wave: Vec<egui::Pos2> = f
        .curve((area.width() / CURVE_PX) as usize)
        .into_iter()
        .map(|(d, r)| egui::pos2(x(d), y(r)))
        .collect();
    wave_line(painter, &wave, dashed, pal);
    if f.wave_clear {
        let (peak, top) = f.fastest();
        let line = [egui::pos2(x(peak), area.top()), egui::pos2(x(peak), y(top))];
        fastest_line(painter, line, dashed, pal);
        if named {
            painter.text(
                egui::pos2(x(peak), area.top() - 2.0),
                egui::Align2::CENTER_BOTTOM,
                poise_picture::fastest_name_in(peak, super::position::names(painter.ctx())),
                small.clone(),
                pal.text,
            );
        }
        // The fastest hour's line is the wave's too, for what keeps
        // clear of it.
        let (from, to) = (area.top(), y(top));
        let steps = ((to - from) / CURVE_PX).max(1.0) as usize;
        wave.extend(
            (0..=steps).map(|i| egui::pos2(x(peak), from + (to - from) * i as f32 / steps as f32)),
        );
    }
    wave
}

/// Where the dial puts a rate at an hour: the rate scale's ends at the
/// `inner` and `outer` rings round `centre`.
struct Dial {
    centre: egui::Pos2,
    inner: f32,
    outer: f32,
    scale: (f64, f64, f64),
}

impl Dial {
    fn radius(&self, r: f64) -> f32 {
        let (lo, hi, _) = self.scale;
        self.inner + ((r - lo) / (hi - lo)) as f32 * (self.outer - self.inner)
    }

    /// The point `rad` out from the centre at `deg` round from 12H.
    fn at(&self, deg: f64, rad: f32) -> egui::Pos2 {
        let a = deg.to_radians() as f32;
        self.centre + Vec2::new(a.sin(), -a.cos()) * rad
    }
}

/// The dial: 12H at the top, each point at its hour, further out when
/// faster; the mean as a dotted ring. The zero ring is not drawn, so the
/// sign reads from the rings' numbers. Gives the stop under the pointer:
/// the point nearest it in bearing, the pointer within the outer ring.
fn draw_dial(ui: &egui::Ui, rect: egui::Rect, pic: &Picture<'_>) -> Option<Stop> {
    let pal = theme::pal(ui);
    let painter = ui.painter_at(rect);
    let (whole, (rect, _)) = (rect, dial_room(&painter, rect, pic));
    // The ring the Dial shares with the Balance, never larger than fits.
    let outer = pic.ring.map_or(dial_ring(rect), |r| r.min(dial_ring(rect)));
    let dial = Dial {
        centre: rect.center(),
        inner: outer * 0.15,
        outer,
        scale: rate_scale(pic),
    };
    // The slowest point's bearing once there is a wave; till then, between
    // two stops.
    let all = pic.all_points();
    let numbers = (!all.is_empty()).then(|| {
        let bearing = pic.fit.map_or(between(0.0), |f| f.slowest().0);
        let mean_r = pic.fit.and(pic.mean.as_ref()).map(|m| dial.radius(m.0));
        (bearing, mean_r)
    });
    // Each wave's mean named on its own slowest bearing (#2672: two,
    // each clear of the other's and both waves' lines, Walter 99).
    let (mut points, lines) = dial_lines(&dial, pic);
    let mut mean_labels: Vec<(egui::Rect, &str)> = Vec::new();
    for (f, (m, name)) in pic
        .waves()
        .into_iter()
        .filter_map(|(_, fit, mean, _)| Some((fit?, mean?)))
    {
        let label = mean_label_at(
            &painter,
            &dial,
            (f.slowest().0, *m, name),
            ((&points, &lines), pic.other.is_some()),
            pal,
        );
        if pic.other.is_some() {
            // The next name never covers this one: its box, in a grid.
            let r = label.0.expand(BACKING);
            let (nx, ny) = ((r.width() / ALONG).ceil(), (r.height() / ALONG).ceil());
            for i in 0..=nx as usize {
                for j in 0..=ny as usize {
                    let (u, v) = (i as f32 / nx, j as f32 / ny);
                    points.push(r.lerp_inside(Vec2::new(u, v)));
                }
            }
        }
        mean_labels.push(label);
    }
    let keep_off = ring_numbers_keep_off(&dial, &all, &mean_labels);
    dial_case(ui, &painter, &dial);
    // The stop being worked on now: its hour name lit (Hugh 129 on #2967).
    let lit = crate::position_lanes::now(ui.ctx()).and_then(Stop::top_deg);
    dial_grid(&painter, &dial, pal, (numbers, lit), &keep_off);
    if let Some(facts) = &pic.facts {
        facts.paint(
            ui,
            &painter,
            (&[whole.left_top() + Vec2::splat(FACT_INSET)], &[]),
            &[],
        );
    }
    let named = pic.other.is_none();
    for (_, fit, mean, hollow) in pic.waves() {
        if let Some(f) = fit {
            dial_wave(
                &painter,
                &dial,
                (f, mean.map(|m| m.0)),
                (pal, hollow, named),
            );
        }
    }
    // With two tests the names go under the points, so a crowded ring
    // never hides a point (Walter 99 on #2721).
    let names_under = pic.other.is_some();
    if names_under {
        mean_names(&painter, &mean_labels, pal);
    }
    for (points, _, _, hollow) in pic.waves() {
        for &(deg, r, se) in points {
            let p = dial.at(deg, dial.radius(r));
            // The ± along the spoke, out and in.
            if let Some(e) = se {
                let (a, b) = (
                    dial.at(deg, dial.radius(r + e)),
                    dial.at(deg, dial.radius(r - e)),
                );
                painter.line_segment([a, b], egui::Stroke::new(BAR_W, pal.trace_rate));
            }
            point_drawn(&painter, p, None, hollow, pal);
            ring_hovered(&painter, p, (deg, pic.hover), pal);
        }
    }
    if !names_under {
        mean_names(&painter, &mean_labels, pal);
    }
    dial_under(ui, (&dial, whole), &all)
}

/// The stop under the pointer on the dial: the point of `all` nearest it
/// in bearing, the pointer inside `whole` and the outer ring.
fn dial_under(
    ui: &egui::Ui,
    (dial, whole): (&Dial, egui::Rect),
    all: &[(f64, f64, Option<f64>)],
) -> Option<Stop> {
    let pointer = ui.ctx().pointer_hover_pos()?;
    let off = pointer - dial.centre;
    let inside = off.length() <= dial.outer + RING_R;
    if !inside || !whole.contains(pointer) || !ui.clip_rect().contains(pointer) {
        return None;
    }
    // The pointer's bearing round from 12H, as [`Dial::at`] places them.
    let bearing = f64::from(off.x.atan2(-off.y).to_degrees());
    let apart = |deg: f64| {
        let d = (deg - bearing).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    all.iter()
        .map(|p| p.0)
        .min_by(|a, b| apart(*a).total_cmp(&apart(*b)))
        .and_then(stop_at)
}

/// Each mean ring's name, on its backing, where it was placed.
fn mean_names(painter: &egui::Painter, names: &[(egui::Rect, &str)], pal: &theme::Palette) {
    for (at, name) in names {
        backed(painter, at.center(), egui::Align2::CENTER_CENTER, name, pal);
    }
}

/// The room the hours' names keep round the dial's case, points.
const LABEL_ROOM: f32 = 30.0;
/// The gap the lugs keep from the room's top and bottom, points: a
/// short pane's lugs set the dial's size, and never touch its edge.
const CASE_CLEAR: f32 = 2.0;

/// The outer ring's radius of the largest dial whose case fits whole in
/// `rect`: its lugs top and bottom, and the crown with the 3H name past
/// it at the right.
fn dial_ring(rect: egui::Rect) -> f32 {
    let (tall, wide) = case_reach();
    (rect.height() / 2.0 - LABEL_ROOM)
        .min(rect.width() / 2.0 - LABEL_ROOM - 20.0)
        .min((rect.height() / 2.0 - CASE_CLEAR) / tall)
        .min((rect.width() / 2.0 - LABEL_ROOM) / wide)
}

/// How far the case reaches over the outer ring's radius: down to its
/// lugs' tips, and out to the furthest hour name it moves (3H, past the
/// crown).
fn case_reach() -> (f32, f32) {
    let case = poise_case::case(1.0);
    let tall = case
        .shapes
        .iter()
        .flatten()
        .map(|p| p[1].abs())
        .fold(0.0, f64::max);
    let (n, step) = hours();
    let wide = (0..n)
        .filter_map(|i| poise_case::label_r(i as f64 * step, 1.0))
        .fold(poise_case::reach(1.0), f64::max);
    (tall as f32, wide as f32)
}

/// The watch case behind the dial (#1762, Peter's version A), from core's
/// geometry: the shapes outlined, then filled over with the case's face so
/// only their union's outline shows, the crown's knurl, then the bezel
/// filled with the window, the colour behind the dial, and outlined
/// (Hugh on #1772).
fn dial_case(ui: &egui::Ui, painter: &egui::Painter, dial: &Dial) {
    case_drawn(
        ui,
        painter,
        dial.centre,
        &poise_case::case(f64::from(dial.outer)),
    );
}

/// The watch case `case` drawn round `centre`, as [`dial_case`] draws it:
/// for the dial, and seen from the back round the Balance (#2672).
fn case_drawn(ui: &egui::Ui, painter: &egui::Painter, centre: egui::Pos2, case: &poise_case::Case) {
    let pal = theme::pal(ui);
    let (face, line) = theme::case_colours(ui);
    let at = |p: &[f64; 2]| centre + Vec2::new(p[0] as f32, p[1] as f32);
    let outline = |s: &Vec<[f64; 2]>| s.iter().map(at).collect::<Vec<_>>();
    let width = |px: f64| px as f32;
    for s in &case.shapes {
        painter.add(egui::Shape::closed_line(
            outline(s),
            egui::Stroke::new(2.0 * width(poise_case::CASE_LINE_PX), line),
        ));
    }
    // Filled in core's convex pieces, as egui fills only convex shapes
    // (Max, #1773): the lugs are concave.
    for s in &case.convex_parts() {
        painter.add(egui::Shape::convex_polygon(
            outline(s),
            face,
            egui::Stroke::NONE,
        ));
    }
    for [a, b] in &case.knurl {
        painter.line_segment(
            [at(a), at(b)],
            egui::Stroke::new(width(poise_case::KNURL_LINE_PX), line),
        );
    }
    painter.circle(
        centre,
        case.bezel_r as f32,
        pal.window,
        egui::Stroke::new(width(poise_case::BEZEL_LINE_PX), line),
    );
}

/// What the dial's top right says.
const DIAL_KEY: &str = poise_picture::DIAL_KEY;

/// The room the dial takes in `rect`, under the facts box once there is
/// one, which takes the top left corner (Hugh on #1537), and where the
/// key's top right goes: on the box's row where both fit beside each
/// other, else under it.
fn dial_room(
    painter: &egui::Painter,
    rect: egui::Rect,
    pic: &Picture<'_>,
) -> (egui::Rect, egui::Pos2) {
    let corner = rect.right_top() + Vec2::new(-4.0, 4.0);
    let Some(size) = pic.facts.as_ref().map(FactBox::size) else {
        return (rect, corner);
    };
    let key = painter
        .layout_no_wrap(
            DIAL_KEY.into(),
            egui::FontId::proportional(11.0),
            egui::Color32::WHITE,
        )
        .size();
    let head = size.y + 2.0 * FACT_INSET;
    let beside = size.x + 2.0 * FACT_INSET + 16.0 + key.x + 4.0 <= rect.width();
    let (key_at, top) = if beside {
        (corner, head)
    } else {
        (corner + Vec2::new(0.0, head), head + key.y + 4.0)
    };
    (
        egui::Rect::from_min_max(rect.min + Vec2::new(0.0, top), rect.max),
        key_at,
    )
}

/// What a ring number must keep off besides the hours' names: each
/// point's dot and the mean's name with its backing (Hugh, after Walter's
/// walk of #1546).
fn ring_numbers_keep_off(
    dial: &Dial,
    points: &[(f64, f64, Option<f64>)],
    mean_label: &[(egui::Rect, &str)],
) -> Vec<egui::Rect> {
    let mut boxes: Vec<egui::Rect> = points
        .iter()
        .map(|&(d, r, _)| {
            egui::Rect::from_center_size(dial.at(d, dial.radius(r)), Vec2::splat(2.0 * DOT_R))
        })
        .collect();
    boxes.extend(mean_label.iter().map(|(at, _)| at.expand(BACKING)));
    boxes
}

/// Where the mean ring's name goes, and the name: on the slowest point's
/// bearing (Hugh, #1499); half a stop round, one way or the other, when a
/// point would sit under any part of it.
fn mean_label_at<'n>(
    painter: &egui::Painter,
    dial: &Dial,
    (bearing, m, name): (f64, f64, &'n str),
    (keep_off, round): (KeepOff<'_>, bool),
    pal: &theme::Palette,
) -> (egui::Rect, &'n str) {
    let size = painter
        .layout_no_wrap(name.to_string(), egui::FontId::proportional(11.0), pal.text)
        .size();
    let deg = mean_name_off(dial, (bearing, m, size), keep_off, round);
    let at = egui::Align2::CENTER_CENTER.anchor_size(dial.at(deg, dial.radius(m)), size);
    (at, name)
}

/// What a mean's name keeps off on the dial, as drawn: each point, never
/// covered; and, with two tests, each wave's line and fastest line, a few
/// points apart along them (Walter 99 on #2721). One test's name keeps
/// off its points alone, as before.
fn dial_lines(dial: &Dial, pic: &Picture<'_>) -> (Vec<egui::Pos2>, Vec<egui::Pos2>) {
    let points: Vec<egui::Pos2> = pic
        .all_points()
        .iter()
        .map(|&(d, r, _)| dial.at(d, dial.radius(r)))
        .collect();
    let mut at = Vec::new();
    if pic.other.is_none() {
        return (points, at);
    }
    for (_, fit, _, _) in pic.waves() {
        let Some(f) = fit else { continue };
        let curve: Vec<egui::Pos2> = f
            .curve(DIAL_STEPS as usize)
            .into_iter()
            .map(|(d, r)| dial.at(d, dial.radius(r)))
            .collect();
        at.extend(along(&curve));
        if f.wave_clear {
            let (peak, top) = f.fastest();
            at.extend(along(&[dial.centre, dial.at(peak, dial.radius(top))]));
        }
    }
    (points, at)
}

/// What a mean's name keeps off: points it must never cover, then lines
/// it had best not.
type KeepOff<'a> = (&'a [egui::Pos2], &'a [egui::Pos2]);

/// Points along a line through `line`, never more than [`ALONG`] apart.
fn along(line: &[egui::Pos2]) -> Vec<egui::Pos2> {
    let mut out = Vec::new();
    for w in line.windows(2) {
        let n = (w[0].distance(w[1]) / ALONG).ceil().max(1.0) as usize;
        out.extend((0..n).map(|i| w[0].lerp(w[1], i as f32 / n as f32)));
    }
    out.extend(line.last());
    out
}

/// How far apart [`along`] takes points on a line, points: under the
/// smallest a name's box is tall.
const ALONG: f32 = 3.0;

/// Where the mean ring's name of `size` goes: the first of the slowest
/// `bearing` and half a stop either side of it whose whole box, backing
/// and a dot's radius round it, holds none of `keep_off`, as drawn
/// (Walter, #1499), else half a stop past the slowest. With `round` (two
/// tests, Walter 99 on #2721), all round the ring in quarter stops, the
/// nearest place that covers fewest points, then fewest of the lines.
fn mean_name_off(
    dial: &Dial,
    (bearing, m, size): (f64, f64, Vec2),
    (points, lines): KeepOff<'_>,
    round: bool,
) -> f64 {
    let half = hours().1 / 2.0;
    let covered = |deg: f64| {
        // With two tests, a point's whole dot and a gap clear (Walter 99).
        let reach = BACKING + DOT_R + if round { DOT_R + BACKING } else { 0.0 };
        let label = egui::Align2::CENTER_CENTER
            .anchor_size(dial.at(deg, dial.radius(m)), size)
            .expand(reach);
        let under = |v: &[egui::Pos2]| v.iter().filter(|p| label.contains(**p)).count();
        (under(points), under(lines))
    };
    if !round {
        return [bearing, bearing + half, bearing - half]
            .into_iter()
            .find(|&d| covered(d) == (0, 0))
            .unwrap_or(bearing + half);
    }
    let step = half / 2.0;
    let steps = (360.0 / step) as i32 / 2;
    (0..=steps)
        .flat_map(|k| [bearing + f64::from(k) * step, bearing - f64::from(k) * step])
        .min_by_key(|&d| covered(d))
        .unwrap_or(bearing)
}

/// Core's fit round the dial: the mean as a dotted ring, the wave in
/// grey, and its fastest hour as a line from the centre, named, once the
/// wave is clear of the noise.
fn dial_wave(
    painter: &egui::Painter,
    dial: &Dial,
    (f, mean): (&PoiseFit, Option<f64>),
    (pal, dashed, named): (&theme::Palette, bool, bool),
) {
    let steps = DIAL_STEPS as usize;
    let ring_r = dial.radius(mean.unwrap_or(f.wave.mean.value));
    let ring: Vec<egui::Pos2> = (0..=steps)
        .map(|i| dial.at(360.0 * i as f64 / f64::from(DIAL_STEPS), ring_r))
        .collect();
    let dotted = egui::Stroke::new(1.0_f32, pal.text_secondary);
    painter.extend(egui::Shape::dashed_line(&ring, dotted, 1.0, 3.0));
    let wave: Vec<egui::Pos2> = f
        .curve(steps)
        .into_iter()
        .map(|(d, r)| dial.at(d, dial.radius(r)))
        .collect();
    wave_line(painter, &wave, dashed, pal);
    if !f.wave_clear {
        return;
    }
    let (peak, top) = f.fastest();
    let tip = dial.at(peak, dial.radius(top));
    fastest_line(painter, [dial.centre, tip], dashed, pal);
    // Two tests: their lines name the fastest hours (spec 2.4).
    if !named {
        return;
    }
    // Named inside its point, beside the line, with a leader to the
    // point, on a plate of the window at 80%: clear of the hour's name
    // past the ring (Hugh on #1772).
    let out = (tip - dial.centre).normalized();
    let side = Vec2::new(-out.y, out.x);
    let align = egui::Align2([
        lean(side.x, egui::Align::Min, egui::Align::Max),
        lean(side.y, egui::Align::Min, egui::Align::Max),
    ]);
    let galley = painter.layout_no_wrap(
        poise_picture::fastest_name_in(peak, super::position::names(painter.ctx())),
        egui::FontId::proportional(11.0),
        pal.text,
    );
    let at = tip - out * (DOT_R + galley.size().y) + side * DOT_R * 2.0;
    let rect = align.anchor_size(at, galley.size());
    painter.line_segment(
        [tip - out * DOT_R, rect.expand(BACKING).clamp(tip)],
        egui::Stroke::new(1.0_f32, pal.text_secondary),
    );
    painter.rect_filled(
        rect.expand(BACKING),
        BACKING,
        pal.window.gamma_multiply(0.8),
    );
    painter.galley(rect.min, galley, pal.text);
}

/// Which way a label leans off a line pointing `d` along one axis: past
/// its end when the line leans that way, centred when it barely does.
fn lean(d: f32, plus: egui::Align, minus: egui::Align) -> egui::Align {
    if d > LEAN {
        plus
    } else if d < -LEAN {
        minus
    } else {
        egui::Align::Center
    }
}

/// A measured point in the rate's colour, with its ± (`half`, points
/// from the dot to the bar's end) as a bar through it; `hollow` for the
/// fuller of two tests (#2672), a ring on the pane's colour.
fn point_drawn(
    painter: &egui::Painter,
    p: egui::Pos2,
    half: Option<f32>,
    hollow: bool,
    pal: &theme::Palette,
) {
    if let Some(h) = half {
        painter.line_segment(
            [p - Vec2::new(0.0, h), p + Vec2::new(0.0, h)],
            egui::Stroke::new(BAR_W, pal.trace_rate),
        );
    }
    if hollow {
        painter.circle(
            p,
            DOT_R,
            pal.card,
            egui::Stroke::new(1.8_f32, pal.trace_rate),
        );
    } else {
        painter.circle(
            p,
            DOT_R,
            pal.trace_rate,
            egui::Stroke::new(1.5_f32, pal.card),
        );
    }
}

/// The line to a wave's fastest hour, grey, solid or dashed.
fn fastest_line(
    painter: &egui::Painter,
    line: [egui::Pos2; 2],
    dashed: bool,
    pal: &theme::Palette,
) {
    let stroke = egui::Stroke::new(1.2_f32, pal.text_secondary);
    if dashed {
        painter.extend(egui::Shape::dashed_line(&line, stroke, WAVE_DASH, WAVE_GAP));
    } else {
        painter.line_segment(line, stroke);
    }
}

/// The dial's rings at the scale's round rates, with their numbers, and
/// a spoke and name for each upright hour.
/// `numbers`: the bearing the rings' rates go on, and the mean ring's
/// radius, whose name goes there too, so a rate that would sit on it is
/// left out.
fn dial_grid(
    painter: &egui::Painter,
    dial: &Dial,
    pal: &theme::Palette,
    (numbers, lit): (Option<(f64, Option<f32>)>, Option<f64>),
    keep_off: &[egui::Rect],
) {
    let small = egui::FontId::proportional(11.0);
    let grid = egui::Stroke::new(1.0_f32, pal.separator);
    // The hours as the positions are named: "12H", or "6D" (#2940).
    let chosen = super::position::names(painter.ctx());
    let (n_hours, hour_step) = hours();
    let names: Vec<(f64, std::sync::Arc<egui::Galley>)> = (0..n_hours)
        .map(|i| {
            let deg = i as f64 * hour_step;
            let galley =
                painter.layout_no_wrap(hour_short_in(deg, chosen), small.clone(), pal.text);
            (deg, galley)
        })
        .collect();
    let mut name_boxes: Vec<egui::Rect> = names
        .iter()
        .map(|(deg, g)| hour_name_box(dial, *deg, g.size()))
        .collect();
    name_boxes.extend_from_slice(keep_off);
    let (lo, hi, step) = dial.scale;
    let n = ((hi - lo) / step).round() as i64;
    for k in 0..=n {
        let v = lo + k as f64 * step;
        let r = dial.radius(v);
        painter.circle_stroke(dial.centre, r, grid);
        let Some((bearing, mean_r)) = numbers else {
            continue;
        };
        if mean_r.is_some_and(|m| (m - r).abs() < LABEL_H) {
            continue;
        }
        // Each ring's rate on the slowest point's bearing, inside the
        // wave, on the pane's background (Hugh, #1499); left out where it
        // would touch an hour's name (#1530), a point or the mean's name.
        let text = chart_scale::axis_number(v, step);
        let size = painter
            .layout_no_wrap(text.clone(), small.clone(), pal.text)
            .size();
        if !clear_of(dial.at(bearing, r), size, &name_boxes) {
            continue;
        }
        backed(
            painter,
            dial.at(bearing, r),
            egui::Align2::CENTER_CENTER,
            &text,
            pal,
        );
    }
    for (i, (deg, galley)) in names.into_iter().enumerate() {
        let half = i % 2 == 1;
        let ink = if half {
            pal.text_tertiary
        } else {
            pal.text_secondary
        };
        let spoke = [dial.centre, dial.at(deg, dial.outer)];
        let name_at = hour_name_box(dial, deg, galley.size()).min;
        if half {
            painter.extend(egui::Shape::dashed_line(&spoke, grid, 2.0, 3.0));
        } else {
            painter.line_segment(spoke, grid);
        }
        if lit == Some(deg) {
            // Out along its spoke by the lit box's margin and a little
            // more, so the box keeps clear of the crown (Walter 171).
            let out = (dial.at(deg, dial.outer) - dial.centre).normalized() * LIT_OUT;
            crate::position_lanes::lit_galley(painter, name_at + out, galley, pal);
        } else {
            painter.galley(name_at, galley, ink);
        }
    }
}

/// How far a lit hour name moves out along its spoke, points: past its
/// teal box's margin, so the box clears the crown and the lugs.
const LIT_OUT: f32 = 5.0;

/// Where an hour's name of `size` sits round the dial at `deg`.
fn hour_name_box(dial: &Dial, deg: f64, size: Vec2) -> egui::Rect {
    // Past the case where it would cover the name (3H past the crown, the
    // 45° stops clear of the lugs and guards); else just out of the ring.
    let r =
        poise_case::label_r(deg, f64::from(dial.outer)).map_or(dial.outer + HOUR_OUT, |r| r as f32);
    egui::Align2::CENTER_CENTER.anchor_size(dial.at(deg, r), size)
}

/// Whether a label of `size` centred `at`, with its backing, keeps off
/// every box in `others`.
fn clear_of(at: egui::Pos2, size: Vec2, others: &[egui::Rect]) -> bool {
    let label = egui::Align2::CENTER_CENTER
        .anchor_size(at, size)
        .expand(BACKING);
    !others.iter().any(|o| o.intersects(label))
}

/// View's hover, then its Plot's and Dial's, in the position names
/// chosen: by the hour at the top, the Dial's top named "12H"; in Hour
/// Down, which has no H, by the hour at the bottom, the Dial's top named
/// as the picture labels it, "6D" (#2940, Hugh 131).
fn view_hints(names: super::position::Names) -> (&'static str, &'static str, String) {
    let top = hour_short_in(0.0, names);
    let dial = format!("Rate round a watch face, {top} at the top, further out when faster");
    match names {
        super::position::Names::HourDown => (
            "The rate by the hour at the bottom, along a line or round a watch face, and the \
             balance seen from the back: side by side where there is room",
            "Rate along a line, the hour at the bottom across it",
            dial,
        ),
        _ => (
            "The rate by the hour at the top, along a line or round a watch face, and the \
             balance seen from the back: side by side where there is room",
            "Rate along a line, the hour at the top across it",
            dial,
        ),
    }
}

/// Where a Dynamic Poise test begins, crown down, as the about text and
/// New Test's hover name it in `names`: "9H at the top", or "3 Down
/// (3D)" in Hour Down (core `hour_at_top_in`, #2940).
fn first_stop_in(names: super::position::Names) -> String {
    let crown_down = timegrapher_core::session::Position::H9
        .top_deg()
        .expect("crown down is upright");
    timegrapher_core::position_names::hour_at_top_in(crown_down, names)
}

/// New Test's hover on the Dynamic Poise pane: where the test begins, in
/// the position names chosen (#1994): "9H at the top", or "3 Down (3D)"
/// in Hour Down, which has no H.
fn poise_new_test_hint(names: super::position::Names) -> String {
    let first = first_stop_in(names);
    format!(
        "Set a Dynamic Poise Test up on a clear Bench, then press Start Test on the Listen \
         card. It begins at {first} and turns the watch 45° at a time through the eight \
         upright positions."
    )
}

#[cfg(test)]
#[path = "poise_layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
#[path = "poise_hover_tests.rs"]
mod hover_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// The words over the picture and in Info show core's figures with a
    /// true minus, the twice-round terms' too, and the band's chip names
    /// the stop nearest 219.5° (#1960, Shane's eight-stop take: 234 to
    /// 250°, with a twice-round term of −7.6 s/d).
    #[test]
    fn the_words_take_a_true_minus_and_the_chip_names_its_stop() {
        // A wave 44 s/d each way, fastest near 7H30, and a twice-round
        // term of −7.6 s/d.
        let rate = |a: f64| {
            20.0 + 44.0 * (a - 225.0).to_radians().cos() - 7.6 * (2.0 * a).to_radians().cos()
        };
        let amps = [250.0, 245.0, 240.0, 236.0, 234.0, 239.0, 244.0, 248.0];
        let points: Vec<poise::Point> = (0..8)
            .map(|i| poise::Point {
                angle_deg: 45.0 * i as f64,
                rate_s_per_day: rate(45.0 * i as f64),
                rate_se: Some(0.5),
                amplitude_deg: Some(amps[i]),
                amplitude_se: Some(1.0),
            })
            .collect();
        let fit = poise::fit(&points, None).expect("a fit");
        assert!(
            fit.text.contains("-"),
            "core's own text keeps ASCII: {}",
            fit.text
        );
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shown = String::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    words(ui, Some(&fit), "");
                    info_panel(ui, (Some(&fit), ""), &[]);
                });
            });
            shown = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        assert!(
            shown.contains("Twice-round terms: cos 2α \u{2212}"),
            "{shown}"
        );
        let ascii = shown
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'-' && w[1].is_ascii_digit());
        assert!(!ascii, "{shown}");
        assert!(
            shown.contains(
                "At 6H the amplitude is 234°, near 219.5°, where poise barely moves the rate."
            ),
            "{shown}"
        );
    }

    /// The picture's room doesn't depend on how far its pane is scrolled
    /// (#1777): scrolled down, it is what it was at the top.
    #[test]
    fn the_pictures_room_holds_as_the_pane_scrolls() {
        let ctx = egui::Context::default();
        let room = |offset: f32| {
            let mut got = 0.0;
            for _ in 0..2 {
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let bottom = ui.max_rect().top() + 500.0;
                        ui.set_max_height(500.0);
                        crate::theme::scroll(egui::ScrollArea::vertical())
                            .vertical_scroll_offset(offset)
                            .show(ui, |ui| {
                                ui.add_space(100.0);
                                got = picture_room(ui, bottom);
                                ui.add_space(1000.0);
                            });
                    });
                });
            }
            got
        };
        let top = room(0.0);
        assert!(top > PICTURE_H && top < 500.0, "{top}");
        for offset in [100.0, 200.0, 400.0] {
            assert_eq!(room(offset), top, "{offset}");
        }
    }

    /// The plot's key never covers the heavy spot's plate: where the plot
    /// is too narrow for both across its top, the key goes in a row under
    /// it (Walter's walk and Hugh on #1964: five uprights read, the plate
    /// saying "Not stated", clashed from about 1100 down to 950 px).
    #[test]
    fn the_key_never_covers_the_heavy_spot_plate() {
        let rows = vec![("Heavy spot".to_string(), "Not stated".to_string())];
        let key = poise_picture::points_key(5);
        let mut under = 0;
        for w in (300..=720).step_by(10) {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w as f32, 300.0));
            let ctx = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::splat(800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let pic = Picture {
                        points: [270.0, 225.0, 180.0, 135.0, 90.0]
                            .map(|d| (d, 10.0, None))
                            .to_vec(),
                        fit: None,
                        mean: None,
                        facts: Some(FactBox::plain(ui, "t", "plot", rows.clone(), Vec::new())),
                        other: None,
                        this_hollow: false,
                        hover: None,
                        ring: None,
                    };
                    draw_plot(ui, rect, &pic);
                });
            });
            let at = |want: &str| {
                out.shapes.iter().find_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == want => {
                        Some(t.galley.rect.translate(t.pos.to_vec2()))
                    }
                    _ => None,
                })
            };
            let k = at(&key).unwrap_or_else(|| panic!("the key at {w}"));
            // Its dot too, left of its words.
            let k = k.with_min_x(k.left() - KEY_LINE - 6.0);
            under += usize::from(k.top() > rect.bottom() - KEY_ROW_H - 1.0);
            for name in ["Heavy spot", "Not stated"] {
                let p = at(name).unwrap_or_else(|| panic!("{name} at {w}"));
                assert!(!k.intersects(p), "{w}: the key {k:?} over {name} {p:?}");
            }
        }
        assert!(under > 0, "a narrow plot's key is under it");
    }

    /// The facts box keeps its words a dot's width clear of every point's
    /// dot, not only its centre: a high 12H point at the plot's left edge never sits
    /// against "Heavy spot" like a bullet (#1963, Shane's free take).
    #[test]
    fn the_facts_box_keeps_clear_of_a_point_at_its_edge() {
        let rows = vec![("Heavy spot".to_string(), "Not stated".to_string())];
        let rates = [36.0, 20.0, 8.0, -4.0, -10.0, -6.0, 4.0, 18.0];
        // A plot with room for the box somewhere: in a smaller one it goes
        // where it covers the fewest points.
        for w in (480..=960).step_by(20) {
            for h in (260..=380).step_by(30) {
                let rect =
                    egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w as f32, h as f32));
                let ctx = egui::Context::default();
                let out = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let pic = Picture {
                            points: (0..8).map(|i| (45.0 * i as f64, rates[i], None)).collect(),
                            fit: None,
                            mean: None,
                            facts: Some(FactBox::plain(ui, "t", "plot", rows.clone(), Vec::new())),
                            other: None,
                            this_hollow: false,
                            hover: None,
                            ring: None,
                        };
                        draw_plot(ui, rect, &pic);
                    });
                });
                let shapes: Vec<&egui::Shape> = out.shapes.iter().map(|c| &c.shape).collect();
                let Some(words) = shapes.iter().find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.text() == "Heavy spot" => {
                        Some(t.galley.rect.translate(t.pos.to_vec2()))
                    }
                    _ => None,
                }) else {
                    continue;
                };
                for s in &shapes {
                    if let egui::Shape::Circle(c) = s {
                        if (c.radius - DOT_R).abs() < 0.01 {
                            let dot =
                                egui::Rect::from_center_size(c.center, Vec2::splat(2.0 * DOT_R));
                            assert!(
                                !dot.intersects(words.expand(2.0 * DOT_R)),
                                "{w}x{h}: a dot {dot:?} against Heavy spot {words:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// A backed label set past the picture's edge slides back inside it,
    /// whole: the Mean's name at 12H, the plot's last hour (#1794).
    #[test]
    fn a_backed_label_stays_inside_the_picture() {
        let ctx = egui::Context::default();
        let picture = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), Vec2::new(300.0, 200.0));
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let painter = ui.painter_at(picture);
                let pal = theme::pal(ui);
                for x in [picture.left(), picture.right()] {
                    let at = egui::pos2(x, picture.center().y);
                    backed(
                        &painter,
                        at,
                        egui::Align2::CENTER_BOTTOM,
                        "Average +4.0",
                        pal,
                    );
                }
            });
        });
        let names: Vec<egui::Rect> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.rect.translate(t.pos.to_vec2())),
                _ => None,
            })
            .collect();
        assert_eq!(names.len(), 2);
        for r in names {
            assert!(picture.contains_rect(r), "{r:?} inside {picture:?}");
        }
    }

    /// A ring number that would touch an hour's name is left out (#1530):
    /// the outer ring's on the 12H bearing, just under "12H"; one ring in
    /// is clear.
    #[test]
    fn a_ring_number_keeps_off_the_hours_names() {
        let dial = Dial {
            centre: egui::pos2(300.0, 300.0),
            inner: 30.0,
            outer: 200.0,
            scale: (0.0, 20.0, 10.0),
        };
        let names = [hour_name_box(&dial, 0.0, Vec2::new(22.0, 13.0))];
        let number = Vec2::new(14.0, 13.0);
        assert!(!clear_of(dial.at(0.0, dial.outer), number, &names));
        assert!(clear_of(dial.at(0.0, dial.radius(10.0)), number, &names));
    }

    /// The painted facts box takes the first top place clear of the
    /// trace; with both covered, the bottom place farther from it (the
    /// right when they're as far); with
    /// all four covered, the first top place anyway: a fact is never
    /// dropped (Hugh, #1626).
    #[test]
    fn a_painted_facts_box_keeps_clear_of_the_trace_and_is_never_dropped() {
        let ctx = egui::Context::default();
        let mut placed = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rows = vec![("Heavy spot".to_string(), "6H at the top, 180°".to_string())];
                let facts = FactBox::plain(ui, "test facts", "box", rows, Vec::new());
                let p = ui.painter();
                let tops = [egui::pos2(10.0, 10.0), egui::pos2(300.0, 10.0)];
                let bottoms = [egui::pos2(10.0, 300.0), egui::pos2(300.0, 300.0)];
                let size = facts.size();
                let mid = |at: egui::Pos2| at + size / 2.0;
                let under_left = [mid(tops[0])];
                let under_top = [mid(tops[0]), mid(tops[1])];
                // Both tops covered, and a point just past the bottom
                // right's corner: the bottom left is farther from it.
                let near_right = [
                    mid(tops[0]),
                    mid(tops[1]),
                    bottoms[1] - egui::vec2(8.0, 8.0),
                ];
                let under_all = [mid(tops[0]), mid(tops[1]), mid(bottoms[0]), mid(bottoms[1])];
                for trace in [
                    &[][..],
                    &under_left[..],
                    &under_top[..],
                    &near_right[..],
                    &under_all[..],
                ] {
                    placed.push(facts.paint(ui, p, (&tops, &bottoms), trace).min);
                }
            });
        });
        assert_eq!(
            placed,
            [
                egui::pos2(10.0, 10.0),
                egui::pos2(300.0, 10.0),
                egui::pos2(300.0, 300.0),
                egui::pos2(10.0, 300.0),
                egui::pos2(10.0, 10.0),
            ]
        );
    }

    /// Every text `draw` puts on a 600 pt square.
    fn drawn_texts(draw: impl FnOnce(&egui::Ui)) -> Vec<String> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::splat(600.0),
            )),
            ..Default::default()
        };
        let mut draw = Some(draw);
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(d) = draw.take() {
                    d(ui);
                }
            });
        });
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    /// The texts `dial_grid` draws with ring numbers on `bearing`, keeping
    /// off `keep_off` as well as the hours' names.
    fn grid_texts(dial: &Dial, bearing: f64, keep_off: &[egui::Rect]) -> Vec<String> {
        drawn_texts(|ui| {
            let numbers = Some((bearing, None));
            dial_grid(
                ui.painter(),
                dial,
                theme::pal(ui),
                (numbers, None),
                keep_off,
            );
        })
    }

    /// The whole dial drawn: a point on the ring numbers' bearing, at a
    /// ring's own rate, takes that ring's number out (Trevor on #1550).
    #[test]
    fn the_drawn_dial_leaves_out_the_number_under_a_point() {
        let mut pic = Picture {
            points: vec![(0.0, -10.0, None), (90.0, 10.0, None), (180.0, 0.0, None)],
            fit: None,
            mean: None,
            facts: None,
            other: None,
            this_hollow: false,
            hover: None,
            ring: None,
        };
        let (lo, hi, step) = rate_scale(&pic);
        let ring = lo + step;
        let number = chart_scale::axis_number(ring, step);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(600.0));
        let before = drawn_texts(|ui| {
            draw_dial(ui, rect, &pic);
        });
        assert!(before.contains(&number), "{number} in {before:?}");
        // Before a wave the numbers sit between the first two stops.
        pic.points.push((between(0.0), ring, None));
        assert_eq!(rate_scale(&pic), (lo, hi, step));
        let after = drawn_texts(|ui| {
            draw_dial(ui, rect, &pic);
        });
        assert!(!after.contains(&number), "{number} in {after:?}");
    }

    /// Drawn, the outer ring's number on the 12H bearing is left out while
    /// the next ring in keeps its number (#1530, Trevor on #1546).
    #[test]
    fn the_drawn_dial_leaves_out_only_the_number_under_an_hours_name() {
        let dial = Dial {
            centre: egui::pos2(300.0, 300.0),
            inner: 30.0,
            outer: 200.0,
            scale: (0.0, 20.0, 10.0),
        };
        let texts = grid_texts(&dial, 0.0, &[]);
        let (outer, next_in) = (
            chart_scale::axis_number(20.0, 10.0),
            chart_scale::axis_number(10.0, 10.0),
        );
        assert!(texts.iter().any(|t| t == "12H"), "{texts:?}");
        assert!(!texts.contains(&outer), "{texts:?}");
        assert!(texts.contains(&next_in), "{texts:?}");
    }

    /// The slowest dot sits on its own ring's number, since the numbers
    /// ride its bearing: that number is left out, and so is one under the
    /// mean's name, while the rings clear of both keep theirs (Hugh, after
    /// Walter's walk of #1546).
    #[test]
    fn a_ring_number_keeps_off_the_points_and_the_means_name() {
        let dial = Dial {
            centre: egui::pos2(300.0, 300.0),
            inner: 30.0,
            outer: 200.0,
            scale: (-20.0, 20.0, 10.0),
        };
        let number = |v: f64| chart_scale::axis_number(v, 10.0);
        // The slowest point at 6H, -10 s/d, and two others off the bearing.
        let points = [
            (180.0, -10.0, Some(0.5)),
            (0.0, 10.0, None),
            (90.0, 0.0, None),
        ];
        let bare = grid_texts(&dial, 180.0, &ring_numbers_keep_off(&dial, &[], &[]));
        assert!(bare.contains(&number(-10.0)), "{bare:?}");
        assert!(bare.contains(&number(10.0)), "{bare:?}");
        let mean_at = egui::Align2::CENTER_CENTER
            .anchor_size(dial.at(180.0, dial.radius(10.0)), Vec2::new(60.0, 13.0));
        let keep_off = ring_numbers_keep_off(&dial, &points, &[(mean_at, "Average +10.0")]);
        let texts = grid_texts(&dial, 180.0, &keep_off);
        assert!(!texts.contains(&number(-10.0)), "{texts:?}");
        assert!(!texts.contains(&number(10.0)), "{texts:?}");
        assert!(texts.contains(&number(0.0)), "{texts:?}");
        assert!(texts.contains(&number(-20.0)), "{texts:?}");
    }

    /// With two tests, a mean's name keeps off the waves' lines, not
    /// only the points, and goes further round where it must (Walter 99
    /// on #2721): a line through the slowest bearing and half a stop
    /// either side sends it a whole stop round, clear of it.
    #[test]
    fn a_mean_name_keeps_off_a_line_with_two_tests() {
        let dial = Dial {
            centre: egui::pos2(300.0, 300.0),
            inner: 30.0,
            outer: 200.0,
            scale: (0.0, 20.0, 5.0),
        };
        let size = Vec2::new(60.0, 13.0);
        let (bearing, mean) = (180.0, 10.0);
        let half = hours().1 / 2.0;
        let ring = |deg: f64| dial.at(deg, dial.radius(mean));
        let line: Vec<egui::Pos2> = [-half, 0.0, half]
            .iter()
            .flat_map(|d| {
                along(&[
                    dial.centre,
                    ring(bearing + d) + (ring(bearing + d) - dial.centre) * 0.3,
                ])
            })
            .collect();
        assert_eq!(
            mean_name_off(&dial, (bearing, mean, size), (&[], &line), false),
            bearing + half
        );
        let moved = mean_name_off(&dial, (bearing, mean, size), (&[], &line), true);
        assert!((moved - bearing).abs() >= half, "{moved}");
        let r = egui::Align2::CENTER_CENTER
            .anchor_size(ring(moved), size)
            .expand(BACKING);
        assert!(!line.iter().any(|p| r.contains(*p)));
    }

    /// A point under the name's end, not its centre, moves the name off
    /// its bearing: Walter's ETA 2824 run, where "Average +11.2" on the 6H
    /// spoke covered the 6H point at +10.8.
    #[test]
    fn the_mean_name_keeps_off_a_point_under_any_part_of_it() {
        let dial = Dial {
            centre: egui::pos2(300.0, 300.0),
            inner: 30.0,
            outer: 200.0,
            scale: (0.0, 20.0, 5.0),
        };
        let size = Vec2::new(60.0, 13.0);
        let (bearing, mean) = (180.0, 11.2);
        // Clear of the name: it stays on the bearing.
        let drawn = |p: &[(f64, f64, Option<f64>)]| -> Vec<egui::Pos2> {
            p.iter()
                .map(|&(d, r, _)| dial.at(d, dial.radius(r)))
                .collect()
        };
        let far = drawn(&[(0.0, 11.2, None)]);
        assert_eq!(
            mean_name_off(&dial, (bearing, mean, size), (&far, &[]), false),
            bearing
        );
        // At 6H, 0.4 s/d in: 3.4 pt from the name's centre along the
        // spoke, under it. And beside the spoke, under the name's end
        // but 20 pt from its centre, past the old test's reach.
        let at = dial.at(bearing, dial.radius(mean)) + Vec2::new(20.0, 0.0);
        let r_end = dial.centre.distance(at);
        let deg_end = f64::from((at - dial.centre).angle().to_degrees() + 90.0);
        let rate_end = (f64::from(r_end - dial.inner) / f64::from(dial.outer - dial.inner)) * 20.0;
        for under in [(180.0, 10.8, None), (deg_end, rate_end, None)] {
            let moved = mean_name_off(&dial, (bearing, mean, size), (&drawn(&[under]), &[]), false);
            assert_ne!(moved, bearing, "{under:?}");
            assert_eq!((moved - bearing).abs(), hours().1 / 2.0);
        }
    }

    /// What `poise_body` is drawn with in a test: the views, a kept take's
    /// stops, a test on the Bench, a test compared, Info on, and the
    /// pane's size.
    pub(super) struct Case<'a> {
        pub(super) view: [bool; 3],
        pub(super) kept: Option<&'a [timegrapher_core::session::Reading]>,
        pub(super) test: Option<&'a guided::Test>,
        pub(super) compared: Option<&'a Compared>,
        pub(super) info: bool,
        pub(super) size: Vec2,
    }

    impl<'a> Case<'a> {
        /// A 1600 x 900 pane with Info off: a kept take's `kept` stops, or
        /// the start screen.
        pub(super) fn new(
            view: [bool; 3],
            kept: Option<&'a [timegrapher_core::session::Reading]>,
        ) -> Self {
            Case {
                view,
                kept,
                test: None,
                compared: None,
                info: false,
                size: Vec2::new(1600.0, 900.0),
            }
        }
    }

    /// The texts drawn by `poise_body` in a 1600 x 900 pane, with their
    /// places: a kept take's `kept` stops, or the start screen.
    fn body_texts(
        view: [bool; 3],
        kept: Option<&[timegrapher_core::session::Reading]>,
    ) -> Vec<(String, egui::Rect)> {
        case_texts(&Case::new(view, kept))
    }

    /// The texts drawn by `poise_body` for `case`, with their places.
    fn case_texts(case: &Case<'_>) -> Vec<(String, egui::Rect)> {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, case.size)),
            ..Default::default()
        };
        let phase = case.test.map(|_| guided::Phase::Settling(20.0));
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    poise_body(
                        ui,
                        (case.test, phase, None),
                        (case.kept, &[], case.kept.is_some()),
                        None,
                        (case.view, case.info, None),
                        ((20.0, 60.0), case.compared, false),
                    );
                });
            }));
        }
        out.expect("a frame")
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect()
    }

    /// The texts `poise_body` draws for `case` with the positions named
    /// `names`, as Settings › General › Position Names sets them.
    fn case_texts_in(case: &Case<'_>, names: super::super::position::Names) -> Vec<String> {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        super::super::position::set_names(&ctx, names);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, case.size)),
            ..Default::default()
        };
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    poise_body(
                        ui,
                        (case.test, None, None),
                        (case.kept, &[], case.kept.is_some()),
                        None,
                        (case.view, case.info, None),
                        ((20.0, 60.0), case.compared, false),
                    );
                });
            }));
        }
        out.expect("a frame")
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    /// Eight upright stops of a done take, fastest with 6H at the top, at
    /// an amplitude where the heavy spot is named.
    fn eight_stops() -> Vec<timegrapher_core::session::Reading> {
        let mut stops = three_stops();
        let one = stops.remove(0);
        timegrapher_core::session::Position::UPRIGHT
            .iter()
            .map(|&position| {
                let mut r = one.clone();
                r.position = position;
                let deg = position.top_deg().expect("upright");
                r.measurement.rate_s_per_day = Some(30.0 * (deg - 180.0).to_radians().cos());
                r
            })
            .collect()
    }

    /// Whether `t` holds an hour code's H: a digit then H, or H then a
    /// digit ("3H", "7H30").
    fn has_h_code(t: &str) -> bool {
        t.as_bytes().windows(2).any(|w| {
            (w[0].is_ascii_digit() && w[1] == b'H') || (w[0] == b'H' && w[1].is_ascii_digit())
        })
    }

    /// In Hour Down nothing the Dynamic Poise pane draws names an hour
    /// with an H: the fit's words, the facts box, Info, the plot's axis
    /// and hours, the dial's hours, the fastest hour's name and the
    /// Balance view; the axis reads "Hour at the bottom" (#2940, Hugh's
    /// ruling there). Crown's are as before.
    #[test]
    fn hour_down_draws_no_h_in_the_dynamic_poise_pane() {
        use super::super::position::Names;
        let stops = eight_stops();
        let case = Case {
            info: true,
            ..Case::new([true; 3], Some(&stops))
        };
        let crown = case_texts_in(&case, Names::Crown);
        assert!(crown.iter().any(|t| t == "Fastest 6H"), "{crown:?}");
        assert!(crown.iter().any(|t| t == "Hour at the top"), "{crown:?}");
        assert!(
            crown.iter().any(|t| t.contains("6H at the top")),
            "{crown:?}"
        );
        let down = case_texts_in(&case, Names::HourDown);
        let with_h: Vec<&String> = down.iter().filter(|t| has_h_code(t)).collect();
        assert!(with_h.is_empty(), "{with_h:?}");
        assert!(!down.iter().any(|t| t.contains("at the top")), "{down:?}");
        assert!(down.iter().any(|t| t == "Fastest 12D"), "{down:?}");
        assert!(down.iter().any(|t| t == "Hour at the bottom"), "{down:?}");
        assert!(
            down.iter().any(|t| t == "4:30D"),
            "the axis's hours: {down:?}"
        );
        assert!(
            down.iter()
                .any(|t| t.contains("fastest near 12 Down (12D)")),
            "the fit's line: {down:?}"
        );
    }

    /// View's hovers name the Dial's top as its picture labels it: "12H
    /// at the top", or "6D at the top" in Hour Down, with no H; the Plot's
    /// by the hour at the bottom in Hour Down (Hugh 131 on #2972).
    #[test]
    fn views_hovers_name_the_dials_top_as_drawn() {
        use super::super::position::Names;
        let (field, plot, dial) = view_hints(Names::HourDown);
        assert_eq!(
            dial,
            "Rate round a watch face, 6D at the top, further out when faster"
        );
        assert_eq!(plot, "Rate along a line, the hour at the bottom across it");
        assert!(
            !has_h_code(field) && !field.contains("at the top"),
            "{field}"
        );
        let (_, plot, dial) = view_hints(Names::Crown);
        assert_eq!(
            dial,
            "Rate round a watch face, 12H at the top, further out when faster"
        );
        assert_eq!(plot, "Rate along a line, the hour at the top across it");
    }

    /// Eight stops of a done take at `amp`°, its one heavy spot with 4H30
    /// at the top, as two tests far apart in amplitude agree on.
    fn heavy_at_4h30(amp: f64) -> Vec<timegrapher_core::session::Reading> {
        eight_stops()
            .into_iter()
            .map(|mut r| {
                let deg = r.position.top_deg().expect("upright");
                let k = timegrapher_core::poise::amplitude_factor(amp);
                r.measurement.rate_s_per_day =
                    Some(5.0 + 6.0 * k * (deg - 135.0).to_radians().cos());
                r.measurement.amplitude_deg = Some(amp);
                r
            })
            .collect()
    }

    /// With a second test compared, in Hour Down the pane draws core's
    /// answer on both in Info and the heavy spot's place in the facts box
    /// by the stop's Hour Down name, with no H anywhere (Vernon 203 on
    /// #2972).
    #[test]
    fn hour_down_draws_a_two_test_comparison_with_no_h() {
        use super::super::position::Names;
        let this = heavy_at_4h30(290.0);
        let other = poise_compare::Other {
            readings: heavy_at_4h30(170.0),
            wind_h: None,
            marked: None,
        };
        let compared = poise_compare::compared(&this, (None, None), Some(other)).expect("compared");
        assert!(
            compared.comparison.text.contains("with 4H30 at the top"),
            "the heavy spot is named: {}",
            compared.comparison.text
        );
        let case = Case {
            info: true,
            compared: Some(&compared),
            ..Case::new([true; 3], Some(&this))
        };
        let crown = case_texts_in(&case, Names::Crown);
        assert!(
            crown.iter().any(|t| t.starts_with("4H30 at the top, ")),
            "{crown:?}"
        );
        let down = case_texts_in(&case, Names::HourDown);
        let with_h: Vec<&String> = down
            .iter()
            .filter(|t| has_h_code(t) || t.contains("at the top"))
            .collect();
        assert!(with_h.is_empty(), "{with_h:?}");
        assert!(
            down.iter().any(|t| t.starts_with("10:30 Down (10:30D), ")),
            "the facts box's place: {down:?}"
        );
        assert!(
            down.iter()
                .any(|t| t.contains("Heavy spot hangs lowest in 10:30 Down (10:30D)")),
            "Info's note: {down:?}"
        );
    }

    /// Before a test, in Hour Down the about text says where the test
    /// begins and what each step names with no H; Crown's as before.
    #[test]
    fn the_about_text_names_no_h_in_hour_down() {
        use super::super::position::Names;
        let down = about_text_in(20.0, 60.0, false, Names::HourDown);
        assert!(!has_h_code(&down), "{down}");
        assert!(down.contains("from 3 Down (3D), turning"), "{down}");
        assert!(
            down.contains("1. It says which position to turn the watch to.\n"),
            "{down}"
        );
        assert_eq!(
            about_text_in(20.0, 60.0, false, Names::Crown),
            about_text(20.0, 60.0, false)
        );
        let start = case_texts_in(&Case::new([true; 3], None), Names::HourDown);
        assert!(!start.iter().any(|t| has_h_code(t)), "{start:?}");
    }

    /// The place of the text drawn that starts `starts`, if drawn.
    fn text_at(texts: &[(String, egui::Rect)], starts: &str) -> Option<egui::Rect> {
        texts
            .iter()
            .find(|(t, _)| t.starts_with(starts))
            .map(|(_, r)| *r)
    }

    /// Three upright stops of a take that is done.
    pub(super) fn three_stops() -> Vec<timegrapher_core::session::Reading> {
        let s = timegrapher_core::scenarios::all().remove(0);
        let log = timegrapher_core::scenarios::beat_log(&s, 7);
        let mut m = timegrapher_core::session::measure(&log, None, 0.0, log.duration_s);
        m.rate_s_per_day = Some(4.0);
        m.amplitude_deg = Some(270.0);
        timegrapher_core::session::Position::UPRIGHT[..3]
            .iter()
            .map(|&position| timegrapher_core::session::Reading {
                label: String::new(),
                position,
                wind_h: None,
                date: None,
                notes: None,
                duration_s: log.duration_s,
                bph: 28_800,
                bph_set: None,
                bph_set_from: None,
                measurement: m.clone(),
                cycles: Vec::new(),
                shape: None,
                reference: None,
            })
            .collect()
    }

    /// With every view off, core's words on the fit sit under the table,
    /// at its left, not alone in an empty column beside it (#1863, Hugh on
    /// #1853); with a view on, they stay over the picture beside it. On
    /// the start screen with every view off, nothing is drawn under the
    /// about text, which already says when the wave is fitted (Hugh 113
    /// on #2858).
    #[test]
    fn with_every_view_off_the_fit_line_goes_under_the_table() {
        let pending = poise::pending_text();
        let start = body_texts([false; 3], None);
        assert!(text_at(&start, "New Test leads").is_some(), "{start:?}");
        assert!(text_at(&start, &pending).is_none(), "{start:?}");
        // A done take with three upright stops: core's whole line, under
        // every row of the table and at its left.
        let stops = three_stops();
        let needs = poise::unfitted_text(3, true);
        let kept = body_texts([false; 3], Some(&stops));
        let fit = text_at(&kept, &needs).unwrap_or_else(|| panic!("{needs:?} in {kept:?}"));
        assert!(kept.iter().any(|(t, _)| *t == needs), "whole: {kept:?}");
        let table: Vec<egui::Rect> = kept
            .iter()
            .filter(|(t, _)| *t != needs)
            .map(|(_, r)| *r)
            .collect();
        assert!(table.len() > 3, "the table's rows: {kept:?}");
        let left = table.iter().map(|r| r.left()).fold(f32::INFINITY, f32::min);
        let bottom = table
            .iter()
            .map(|r| r.bottom())
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(fit.top() >= bottom, "{fit:?} under the table's {bottom}");
        assert!(
            (fit.left() - left).abs() < 1.0,
            "{fit:?} at the table's {left}"
        );
        for view in [
            [true, false, false],
            [false, true, false],
            [false, false, true],
        ] {
            for (texts, line) in [
                (body_texts(view, None), pending.as_str()),
                (body_texts(view, Some(&stops)), needs.as_str()),
            ] {
                let fit = text_at(&texts, line).unwrap_or_else(|| panic!("{view:?} {texts:?}"));
                // Beside the table's column, and not under the table.
                let bottom = texts
                    .iter()
                    .filter(|(t, r)| t != line && r.right() < guided::POISE_TABLE_W)
                    .map(|(_, r)| r.bottom())
                    .fold(f32::NEG_INFINITY, f32::max);
                assert!(fit.left() > guided::POISE_TABLE_W, "{view:?}: {fit:?}");
                assert!(fit.top() < bottom, "{view:?}: {fit:?} over {bottom}");
            }
        }
    }

    /// With every view off on a narrow pane, Info comes under the fit
    /// line, at the table's left, and everything under the table keeps to
    /// the table's width (Trevor 227 on #2858: a done take of three
    /// upright stops, 1000 x 900, Info on).
    #[test]
    fn with_every_view_off_info_follows_the_fit_line_in_the_tables_width() {
        let stops = three_stops();
        let needs = poise::unfitted_text(3, true);
        let texts = case_texts(&Case {
            info: true,
            size: Vec2::new(1000.0, 900.0),
            ..Case::new([false; 3], Some(&stops))
        });
        let fit = text_at(&texts, &needs).unwrap_or_else(|| panic!("{texts:?}"));
        let left = texts
            .iter()
            .map(|(_, r)| r.left())
            .fold(f32::INFINITY, f32::min);
        let title = text_at(&texts, poise_picture::TITLE).unwrap_or_else(|| panic!("{texts:?}"));
        assert!(title.top() >= fit.bottom(), "Info {title:?} under {fit:?}");
        assert!(
            (title.left() - left).abs() < 1.0,
            "Info {title:?} at {left}"
        );
        let note = poise::null_band_note();
        assert!(text_at(&texts, &note).is_some(), "Info's note: {texts:?}");
        for (t, r) in texts.iter().filter(|(_, r)| r.top() >= fit.top()) {
            assert!(
                r.right() <= left + guided::POISE_TABLE_W + 1.0,
                "{t:?} at {r:?} past the table's width"
            );
        }
    }

    /// With every view off, core's line stays under the table while a test
    /// runs with no stop in yet, and with a test picked to compare before
    /// one starts: only the start screen has nothing under the about text
    /// (Hugh 113, Trevor 227 on #2858).
    #[test]
    fn with_every_view_off_a_running_or_compared_test_keeps_its_line() {
        let test = guided::Test::poise();
        let pending = poise::pending_text();
        let running = case_texts(&Case {
            test: Some(&test),
            ..Case::new([false; 3], None)
        });
        let fit = text_at(&running, &pending).unwrap_or_else(|| panic!("{running:?}"));
        assert!(fit.left() < guided::POISE_TABLE_W, "{fit:?}");
        assert!(
            running
                .iter()
                .filter(|(_, r)| r.bottom() <= fit.top())
                .count()
                > 3,
            "under the table: {running:?}"
        );
        let other = poise_compare::Other {
            readings: three_stops(),
            wind_h: None,
            marked: None,
        };
        let compared = poise_compare::compared(&[], (None, None), Some(other)).expect("compared");
        let needs = poise::unfitted_text(3, true);
        let both = case_texts(&Case {
            compared: Some(&compared),
            ..Case::new([false; 3], None)
        });
        for line in [needs.as_str(), pending.as_str()] {
            let at = text_at(&both, line).unwrap_or_else(|| panic!("{line:?} in {both:?}"));
            assert!(at.left() < guided::POISE_TABLE_W, "{line:?} {at:?}");
            assert!(
                both.iter().filter(|(_, r)| r.bottom() <= at.top()).count() > 3,
                "{line:?} under the table: {both:?}"
            );
        }
    }

    /// The about text writes Settle and Each Position as their fields do
    /// (#1960, Hugh 102 on #2128): "1 min", never "60 s".
    #[test]
    fn the_about_text_writes_each_length_as_its_field_does() {
        let at_60 = about_text(20.0, 60.0, false);
        assert!(
            at_60.contains("\n2. It lets the watch settle 20 s.\n"),
            "{at_60}"
        );
        assert!(
            at_60.contains("\n3. It measures it for 1 min and fills in its row.\n"),
            "{at_60}"
        );
        let settle_60 = about_text(60.0, 45.0, false);
        assert!(
            settle_60.contains("\n2. It lets the watch settle 1 min.\n"),
            "{settle_60}"
        );
        let at_45 = about_text(20.0, 45.0, false);
        assert!(
            at_45.contains("\n3. It measures it for 45 s and fills in its row.\n"),
            "{at_45}"
        );
    }
}
