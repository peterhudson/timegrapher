//! The Complication pane (#1576, Hugh's spec, Peter's calls of 13 Nov
//! 2026): the guided test with a complication off, on, then off again in
//! one position, its table, and three plots on one time axis, Amplitude,
//! Rate, then Beat Error, each with the two Offs joined and its finding in
//! words. Every figure and word is core's
//! ([`timegrapher_core::complication`]); this lays them out.

use super::*;
use timegrapher_core::chart_scale;
use timegrapher_core::complication::{self, Change};
use timegrapher_core::figure_text::true_minus;
use timegrapher_core::library::length_text;
use timegrapher_core::session::Measurement;
use timegrapher_core::steadiness::SeriesKind;

/// The table's width: the stretch's name and its three figures.
const TABLE_W: f32 = 400.0;
/// The least width of the plots.
const PLOTS_MIN_W: f32 = 360.0;
/// The pane width Info needs to sit beside the rest.
const INFO_BESIDE_W: f32 = 1180.0;
/// Each plot's least height to read, under its title and unit (Hugh on
/// #1799), the track's over them, and the time axis's under them, points.
const PLOT_MIN_H: f32 = 120.0;
const TRACK_H: f32 = 16.0;
const AXIS_H: f32 = 34.0;
/// A plot's margins: left for its numbers, top for its title and the
/// room its top number takes above its line.
const LEFT: f32 = 70.0;
const RIGHT: f32 = 14.0;
const TITLE_H: f32 = 30.0;
/// The room under a plot's lowest line: half its number's height, then
/// the 12 points the Charts lanes leave before the next plot's title
/// (Hugh).
const FOOT_H: f32 = 20.0;
/// A point's radius, its ± bar's width, and the ring's radius.
const DOT_R: f32 = 4.2;
const BAR_W: f32 = 1.5;
const RING_R: f32 = 4.0;
/// The bracket's reach right of the On point, points.
const BRACKET: f32 = 8.0;
/// The Offs' dashed line: its dashes and gaps, points.
const DASH: f32 = 6.0;
const DASH_GAP: f32 = 4.0;
/// The least span of a plot's scale, in places of its figure: five
/// steps of 1° or 0.1 s/d, never ticks of 0.02° (Walter).
const MIN_SPAN_PLACES: f32 = 5.0;
/// How many marks the time axis wants at most.
const TIME_MARKS: f32 = 6.0;
/// The gap between the key's parts, and a mark's room before its words,
/// points.
const KEY_GAP: f32 = 14.0;
const KEY_MARK_W: f32 = 2.0 * RING_R + 8.0;

/// The one length of `lengths`, to the second; None where they differ or
/// there are none.
fn one_length(lengths: &[f64]) -> Option<f64> {
    let first = lengths.first()?.round();
    lengths.iter().all(|l| l.round() == first).then_some(first)
}

/// One stretch on the plots: its middle, seconds from the test's start,
/// and its figures.
struct Point {
    t: f64,
    f: complication::Figures,
}

impl TimegrapherApp {
    /// The Complication Test, if that is the guided test on the Bench.
    pub(super) fn complication_test(&self) -> Option<&guided::Test> {
        self.bench
            .test
            .guided
            .as_ref()
            .filter(|t| t.kind == guided::Kind::Complication)
    }

    /// The test the pane shows: the one on the Bench, else an opened
    /// take's once read (Walter on #1799).
    pub(super) fn complication_shown(&self) -> Option<&guided::Test> {
        self.complication_test().or_else(|| {
            self.bench
                .test
                .complication_saved
                .as_ref()
                .filter(|t| t.readings.is_some())
        })
    }

    /// An opened take's Complication Test from its session file at
    /// `dir`, the stretches core's `complication::measured_stretches`
    /// finds in it (#1620), of a test stopped early too (#4181).
    pub(super) fn load_saved_complication(&mut self, dir: &std::path::Path) {
        let m = read_manifest(dir).ok().flatten().map(|(m, _)| m);
        let settled = self.settled_lengths().first().copied();
        let times = (self.opened_test_began_s(), settled);
        self.bench.test.complication_saved = m
            .as_ref()
            .and_then(complication::measured_stretches)
            .and_then(|(p, spans)| Some((Position::of_core(p)?, spans)))
            .and_then(|(p, spans)| guided::Test::saved_complication(p, &spans, times));
        if self.bench.test.complication_saved.is_some() {
            self.reveal_pane(Pane::Complication);
        }
    }

    /// The opened take's Complication Test, read once its beats are in
    /// and no test is on the Bench.
    fn saved_complication_read(&mut self) -> Option<&guided::Test> {
        if self.bench.test.guided.is_some() || self.running() {
            return None;
        }
        let unread = self
            .bench
            .test
            .complication_saved
            .as_ref()
            .is_some_and(|t| t.readings.is_none());
        if unread && self.bench.recording.batch.is_none() {
            let log = self
                .bench
                .recording
                .live
                .as_ref()
                .and_then(steady::log_of)?;
            let clock = self.reading_clock(log.duration_s);
            let bph = self
                .bench
                .recording
                .live
                .as_ref()
                .and_then(|l| l.config().analysis.bph);
            let masked = self.bench.take.masked.clone();
            let breaks = self.bench.take.take_breaks.clone();
            if let Some(t) = self.bench.test.complication_saved.as_mut() {
                t.breaks = breaks.unwrap_or_default();
                t.bph_set = bph;
                t.finish(&log, clock.as_ref(), &masked);
            }
        }
        self.bench
            .test
            .complication_saved
            .as_ref()
            .filter(|t| t.readings.is_some())
    }

    /// The pane's toolbar: New Test or Cancel Test while none runs, the
    /// Settle and Each Stretch every guided test shares, and Copy.
    pub(super) fn complication_settings(&mut self, ui: &mut egui::Ui) {
        let running = self.guided_running();
        // The quantities first, at the left, always there, as on every
        // pane that plots them; all off leaves the table and words
        // (design guide section 9, #1852).
        crate::steady::chart_switches(ui, &mut self.bench.panes_view.complication_series);
        theme::bar_gap(ui);
        if !running {
            if self.ready_test() == Some(NewTake::Complication) {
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
                "Set a Complication Test up on a clear Bench, in the position the card shows, \
                 then press Start Test on the Listen card. It measures the watch with the \
                 complication off, on, then off again.",
                true,
                self.new_test_why_not(),
            ) {
                self.new_take(NewTake::Complication, false);
            }
            theme::bar_gap(ui);
        }
        self.positions_lengths(ui, running, ("Each Stretch", guided::Kind::Complication));
        theme::bar_gap(ui);
        let shown = self.complication_shown();
        let nothing = self.no_export(shown.is_some_and(|t| !t.readings_so_far().is_empty()));
        if theme::tool_word_button(
            ui,
            Icon::Copy,
            "Copy",
            "Copy the watch, its calibre, the table with tabs between the columns, and the \
             findings in words, to paste into a spreadsheet or a message",
            false,
            nothing,
        ) {
            if let Some(text) = self.complication_export(ui.ctx(), '\t') {
                ui.ctx().copy_text(text);
                self.info_msg("Copied the Complication table".to_string());
            }
        }
    }

    /// The test the pane shows as text, fields split by `sep`. An opened
    /// take's says when it began and its lengths by the marks the take
    /// kept, and leaves out what they don't say (#3904).
    pub(super) fn complication_export(&self, ctx: &egui::Context, sep: char) -> Option<String> {
        let about = self.guided_about();
        if let Some(t) = self.complication_test() {
            return Some(guided::export_text(t, &about, sep));
        }
        let t = self.complication_shown()?;
        let began = self
            .opened_test_began_s()
            .zip(self.take_wall(ctx))
            .map(|(s, wall)| wall.unix_at(s));
        let each: Vec<f64> = t.stretches().iter().map(|s| s.2 - s.1).collect();
        let lengths = (one_length(&self.settled_lengths()), one_length(&each));
        Some(guided::opened_complication_text(
            t, &about, began, lengths, sep,
        ))
    }

    /// The pane's toolbar, with the Info toggle pinned at its right.
    pub(super) fn complication_tools(&mut self, ui: &mut egui::Ui, title: &str) {
        let mut info = self.bench.panes_view.complication_info;
        let hint = "Info: how On less Off and its ± are worked out";
        theme::pane_toolbar_info(ui, title, &help::COMPLICATION, (&mut info, hint), |ui| {
            self.complication_settings(ui);
            self.export_button(ui, Pane::Complication);
        });
        self.bench.panes_view.complication_info = info;
    }

    /// The pane: the banner while the test runs, then the table and the
    /// three plots, and the Info panel.
    pub(super) fn complication_pane(&mut self, ui: &mut egui::Ui) {
        // Where Keep This Test? keeps clear of, as the other tests'.
        if self.complication_test().is_some() {
            self.bench.panes_view.results_rects[0] = Some(ui.max_rect());
        }
        let now = self.bench.recording.live.as_ref().map(|l| l.duration_s());
        let phase = match (self.bench.test.guided.as_mut(), now) {
            (Some(t), Some(now)) if t.kind == guided::Kind::Complication => Some(t.tick(now)),
            _ => None,
        };
        let phase = self.shown_phase(phase);
        let live = match phase {
            Some(guided::Phase::Measuring(_)) => self.guided_live(ui.ctx()),
            _ => None,
        };
        let lengths = (
            self.bench.session.settle_len(),
            self.bench.test.guided_measure_s,
        );
        // No test on the Bench: an opened take's own, read again (#1620).
        if self.complication_test().is_none() {
            let _ = self.saved_complication_read();
        }
        let test = self.complication_test().or_else(|| {
            self.bench
                .test
                .complication_saved
                .as_ref()
                .filter(|t| self.bench.test.guided.is_none() && t.readings.is_some())
        });
        let action = complication_body(
            ui,
            (test, phase, live.as_ref()),
            (
                now,
                lengths,
                self.ready_test() == Some(NewTake::Complication),
            ),
            (
                self.bench.panes_view.complication_info,
                self.bench.panes_view.complication_series,
            ),
            self.bench.take.rev.opens,
        );
        if let (Some(action), Some(now)) = (action, now) {
            self.apply_guided_action(action, now);
        }
    }
}

/// The pane's body under its toolbar; what a banner button asked for.
fn complication_body(
    ui: &mut egui::Ui,
    (test, phase, live): (
        Option<&guided::Test>,
        Option<guided::Phase>,
        Option<&guided::FreeCell>,
    ),
    (now, (settle_s, measure_s), ready): (Option<f64>, (f64, f64), bool),
    (info, shown): (bool, [bool; 3]),
    opens: u64,
) -> Option<guided::Action> {
    let bottom = ui.available_rect_before_wrap().bottom();
    // Each take opened starts at the top, the same one opened again
    // too; the place is kept while it stays open (Hugh, #1801).
    let shown_open = egui::Id::new("complication take");
    let top = ui.data_mut(|d| {
        let fresh = d.get_temp::<u64>(shown_open) != Some(opens);
        d.insert_temp(shown_open, opens);
        fresh
    });
    let layout = test_body::Layout {
        table_ws: vec![TABLE_W],
        result_min_w: PLOTS_MIN_W,
        info_beside_w: INFO_BESIDE_W,
        rule_h: 3.0 * PLOT_MIN_H,
        top,
        under: false,
    };
    // Over the table, on a narrow pane, the plots take their least height
    // so the table shows under them (Walter).
    let side_w = ui.available_width() - TABLE_W - test_body::GAP;
    let plots = |ui: &mut egui::Ui| {
        let over = ui.available_width() > side_w + 1.0;
        plots_block(ui, (test, now), (!over).then_some(bottom), shown);
    };
    let estimate =
        test.and_then(|t| timegrapher_core::text_report::estimate_note(t.readings_so_far()));
    // The stretch hovered: the table's row under the pointer, else the
    // plots' (#1729), kept for the next frame's drawing.
    let (hover_id, table_id) = guided::complication_hover_ids();
    crate::position_lanes::no_row_hovered::<usize>(ui, table_id);
    let action = test_body::test_body(
        ui,
        ("complication pane", &layout),
        (test, phase, live, None),
        info,
        &test_body::Parts {
            about: about_text(settle_s, measure_s, ready),
            table: None,
            kept: None,
            none_measured: false,
            result: &plots,
            info: &|ui| info_panel(ui, estimate),
        },
    );
    let plot = ui.data(|d| d.get_temp::<Option<usize>>(plots_hover_id()).flatten());
    crate::position_lanes::keep_hovered(ui, (hover_id, table_id), plot);
    action
}

/// Where the plots keep the stretch under the pointer this frame.
fn plots_hover_id() -> egui::Id {
    egui::Id::new("complication plots hover")
}

/// What the pane says before a test: how the test runs, led by the
/// button to press next: New Test, or Start Test on the Listen card once
/// a test is set up (#2184), as the Positions Test's.
fn about_text(settle_s: f64, measure_s: f64, ready: bool) -> String {
    let lead = if ready {
        "Start Test, on the Listen card,"
    } else {
        "New Test"
    };
    format!(
        "{lead} measures the watch in the position the card shows, with its \
         complication off, on, then off again:\n\
         1. It says when to turn the complication on or off.\n\
         2. It lets the watch settle {settle}.\n\
         3. It measures it for {measure} and fills in its row.\n\
         After the third, the test ends by itself, gives On less Off and keeps the take.",
        settle = timegrapher_core::figure_text::duration_text(settle_s),
        measure = timegrapher_core::figure_text::duration_text(measure_s),
    )
}

/// The Info panel: how On less Off and its ± are worked out, in core's
/// words, then `estimate`, that a co-axial's amplitudes are estimates.
fn info_panel(ui: &mut egui::Ui, estimate: Option<&str>) {
    let pal = theme::pal(ui);
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(theme::caption("Complication").color(pal.text_secondary));
    // Core's short paragraphs, each its own label (Hugh).
    for para in complication::method_note().split("\n\n").chain(estimate) {
        ui.add(
            egui::Label::new(RichText::new(para).small().color(pal.text))
                .wrap()
                .selectable(true),
        );
        ui.add_space(4.0);
    }
}

/// The plots `shown` on one time axis, with the track naming each
/// stretch over them and the key under them, in the room left above
/// `bottom`. The stretch hovered there or in the table has a line down
/// all of them and its figures in their titles (#1729).
fn plots_block(
    ui: &mut egui::Ui,
    (test, now): (Option<&guided::Test>, Option<f64>),
    bottom: Option<f32>,
    shown: [bool; 3],
) {
    let kinds: Vec<SeriesKind> = complication::SHOWN
        .into_iter()
        .filter(|q| {
            shown[crate::steady::SERIES
                .iter()
                .position(|k| k == q)
                .unwrap_or(0)]
        })
        .collect();
    // Every plot off: the table and words alone, no track or axis (#1852).
    if kinds.is_empty() {
        ui.data_mut(|d| d.insert_temp::<Option<usize>>(plots_hover_id(), None));
        return;
    }
    let n = kinds.len() as f32;
    let w = ui.available_width().max(PLOTS_MIN_W);
    // Whether any stretch shown has a ± bar drawn.
    let bars = test.is_some_and(|t| {
        let stretches = t.readings_so_far().iter().map(|r| &r.measurement);
        complication::figures_of(stretches).iter().any(|f| {
            kinds
                .iter()
                .any(|&q| complication::figure(q, f).is_some_and(|f| f.se.is_some()))
        })
    });
    let key_h = key_height(ui, w, bars) + 6.0;
    // A plot's title, its unit line and the room under it, besides what
    // it draws.
    let chrome = TITLE_H
        + crate::hour_steps::UNIT_H
        + ui.text_style_height(&egui::TextStyle::Body) / 2.0
        + FOOT_H;
    // Over the table on a narrow pane, each its least.
    let plot_h = bottom.map_or(PLOT_MIN_H + chrome, |bottom| {
        let room = bottom - ui.cursor().top() - TRACK_H - AXIS_H - key_h;
        (room / n).max(PLOT_MIN_H + chrome)
    });
    let h = TRACK_H + n * plot_h + AXIS_H;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
    let hover = ui.data(|d| d.get_temp::<Option<usize>>(guided::complication_hover_ids().0));
    let middles = draw_plots(ui, rect, (plot_h, &kinds), (test, now), hover.flatten());
    // The stretch nearest the pointer across the plots.
    let at = resp.hover_pos().and_then(|p| {
        middles
            .iter()
            .min_by(|a, b| (a.1 - p.x).abs().total_cmp(&(b.1 - p.x).abs()))
            .map(|m| m.0)
    });
    ui.data_mut(|d| d.insert_temp(plots_hover_id(), at));
    plot_key(ui, bars);
}

/// The time the plots span, seconds of the session: from the test's start
/// to now, or to the last stretch's end, and never under the three
/// stretches' own length.
fn time_span(test: &guided::Test, now: Option<f64>) -> (f64, f64) {
    let t0 = test.began_s().unwrap_or(0.0);
    let end = test
        .stretches()
        .iter()
        .map(|&(_, _, b)| b)
        .fold(now.unwrap_or(t0), f64::max);
    let least = complication::ORDER.len() as f64 * (test.settle_s + test.measure_s);
    (t0, end.max(t0 + least))
}

/// The time axis's step, seconds: the first of the app's time steps
/// ([`theme::TIME_STEPS`]), in whole seconds, that gives no more than
/// [`TIME_MARKS`] marks over `span`.
fn time_step(span: f64) -> f64 {
    let most = f64::from(TIME_MARKS);
    let whole = theme::TIME_STEPS
        .iter()
        .copied()
        .filter(|s| s.fract() == 0.0);
    whole
        .clone()
        .find(|s| span / s <= most)
        .or_else(|| whole.clone().next_back())
        .unwrap_or(span)
}

/// The plots of `kinds`, the track over them and the time axis under
/// them, and the `hover`ed stretch's line down them; each stretch's index
/// and its middle's x.
fn draw_plots(
    ui: &egui::Ui,
    rect: egui::Rect,
    (plot_h, kinds): (f32, &[SeriesKind]),
    (test, now): (Option<&guided::Test>, Option<f64>),
    hover: Option<usize>,
) -> Vec<(usize, f32)> {
    let pal = theme::pal(ui);
    let painter = ui.painter_at(rect);
    let left = rect.left() + LEFT;
    let right = rect.right() - RIGHT;
    let (t0, t1) = test.map_or((0.0, 1.0), |t| time_span(t, now));
    let x = |t: f64| left + ((t - t0) / (t1 - t0)) as f32 * (right - left);
    if let Some(t) = test {
        draw_track(&painter, t, now, (rect.top(), &x), pal);
    }
    let readings = test.map_or(&[][..], |t| t.readings_so_far());
    let measurements: Vec<Measurement> = readings.iter().map(|r| r.measurement.clone()).collect();
    let points: Vec<Point> = measurements
        .iter()
        .zip(complication::figures_of(&measurements))
        .map(|(m, f)| Point {
            t: complication::middle(m),
            f,
        })
        .collect();
    let grid = egui::Stroke::new(1.0_f32, pal.separator);
    let step = time_step(t1 - t0);
    let plots_top = rect.top() + TRACK_H;
    let plots_bottom = plots_top + kinds.len() as f32 * plot_h;
    let mut k = 0.0;
    let mut marks = Vec::new();
    while t0 + k * step <= t1 {
        let at = x(t0 + k * step);
        marks.push(at);
        painter.text(
            egui::pos2(at, plots_bottom + 4.0),
            egui::Align2::CENTER_TOP,
            length_text(k * step),
            egui::FontId::proportional(11.0),
            pal.text_secondary,
        );
        k += 1.0;
    }
    painter.text(
        egui::pos2(right, plots_bottom + AXIS_H),
        egui::Align2::RIGHT_BOTTOM,
        "Time, min:s",
        egui::FontId::proportional(11.0),
        pal.text_secondary,
    );
    let hovered = hover.and_then(|i| points.get(i));
    if let Some(p) = hovered {
        let line = egui::Stroke::new(1.0_f32, pal.text_secondary);
        painter.vline(x(p.t), egui::Rangef::new(plots_top, plots_bottom), line);
    }
    // The top tick's label clear of the unit line, as the other test
    // panes leave it (Walter on #1761).
    let clear = ui.text_style_height(&egui::TextStyle::Body) / 2.0;
    for (i, &q) in kinds.iter().enumerate() {
        let top = plots_top + i as f32 * plot_h;
        let area = egui::Rect::from_min_max(
            egui::pos2(left, top + TITLE_H + crate::hour_steps::UNIT_H + clear),
            egui::pos2(right, top + plot_h - FOOT_H),
        );
        for &at in &marks {
            painter.vline(at, area.y_range(), grid);
        }
        let change = complication::change(q, &measurements);
        // The hovered stretch's figure, with its ±, in the title.
        let value = hovered
            .and_then(|p| complication::figure(q, &p.f))
            .map(|f| true_minus(&complication::figure_text(q, f)));
        let title = (q, change, value);
        plot_title(&painter, egui::pos2(rect.left(), top), title, pal);
        draw_one(&painter, area, (q, &points, change), &x, pal);
    }
    points
        .iter()
        .enumerate()
        .map(|(i, p)| (i, x(p.t)))
        .collect()
}

/// The track over the plots: each stretch named, faint while it settles.
fn draw_track(
    painter: &egui::Painter,
    test: &guided::Test,
    now: Option<f64>,
    (top, x): (f32, &dyn Fn(f64) -> f32),
    pal: &theme::Palette,
) {
    let font = egui::FontId::proportional(11.0);
    let spans = test.measured(now.unwrap_or(0.0));
    for (i, &(from, to)) in spans.iter().enumerate() {
        let settle_from = from - test.settle_s;
        let band = |a: f64, b: f64, c: egui::Color32| {
            let r =
                egui::Rect::from_min_max(egui::pos2(x(a), top), egui::pos2(x(b), top + TRACK_H));
            painter.rect_filled(r, 2.0, c);
        };
        // One block for the stretch, its settle a lighter fill of the same
        // bar, in the strip's proportion (Hugh's spec).
        band(settle_from, to, pal.control);
        let veil = egui::Rect::from_min_max(
            egui::pos2(x(settle_from), top),
            egui::pos2(x(from), top + TRACK_H),
        );
        let left_round = egui::CornerRadius {
            nw: 2,
            sw: 2,
            ne: 0,
            se: 0,
        };
        let shade = pal.card.gamma_multiply(1.0 - strip::SETTLE_OF_MEASURED);
        painter.rect_filled(veil, left_round, shade);
        painter.text(
            egui::pos2(x(settle_from) + 4.0, top + TRACK_H / 2.0),
            egui::Align2::LEFT_CENTER,
            test.step_code(i),
            font.clone(),
            pal.text,
        );
    }
}

/// A plot's title: its name in bold, then core's finding once all three
/// stretches are in.
fn plot_title(
    painter: &egui::Painter,
    at: egui::Pos2,
    (q, change, value): (SeriesKind, Option<Change>, Option<String>),
    pal: &theme::Palette,
) {
    let name = painter.layout_no_wrap(q.title().to_string(), theme::semibold(13.0), pal.text);
    let mut w = name.size().x;
    painter.galley(at, name, pal.text);
    if let Some(v) = value {
        let colour = crate::steady::series_colour(q, pal);
        let r = painter.text(
            at + Vec2::new(w, 0.0),
            egui::Align2::LEFT_TOP,
            format!("  {v}"),
            egui::FontId::proportional(13.0),
            colour,
        );
        w += r.width();
    }
    if let Some(c) = change {
        painter.text(
            at + Vec2::new(w, 0.0),
            egui::Align2::LEFT_TOP,
            format!(
                " · {}",
                true_minus(&complication::finding_text(q, c.on_less_off))
            ),
            egui::FontId::proportional(13.0),
            pal.text,
        );
    }
}

/// One plot: its scale's lines and numbers, each stretch at its middle
/// with its ±, the Offs joined dashed, and once all three are in the ring
/// where On would sit with the complication off and the bracket from it to
/// On.
fn draw_one(
    painter: &egui::Painter,
    area: egui::Rect,
    (q, points, change): (SeriesKind, &[Point], Option<Change>),
    x: &dyn Fn(f64) -> f32,
    pal: &theme::Palette,
) {
    let figs: Vec<(f64, complication::Figure)> = points
        .iter()
        .filter_map(|p| Some((p.t, complication::figure(q, &p.f)?)))
        .collect();
    let mut values: Vec<f64> = figs
        .iter()
        .flat_map(|(_, f)| {
            let e = f.se.unwrap_or(0.0);
            [f.value - e, f.value + e]
        })
        .collect();
    values.extend(change.map(|c| c.off.value));
    let grid = egui::Stroke::new(1.0_f32, pal.separator);
    let label_h = painter
        .layout_no_wrap("0".into(), egui::FontId::proportional(11.0), pal.text)
        .size()
        .y;
    let Some((lo, hi, base, step)) = value_scale(q, values, area.height(), label_h) else {
        painter.hline(area.x_range(), area.bottom(), grid);
        return;
    };
    let y = |v: f64| area.bottom() - ((v - lo) / (hi - lo)) as f32 * area.height();
    let n = ((hi - lo) / base).round() as i64;
    // The scale's lines at its own step, those on the rounder one kept.
    let on_step = |v: f64| ((v / step).round() * step - v).abs() < base / 2.0;
    for v in (0..=n)
        .map(|k| lo + k as f64 * base)
        .filter(|&v| on_step(v))
    {
        painter.hline(area.x_range(), y(v), grid);
        // Bare, as the other test panes' ticks (Hugh on #1761).
        painter.text(
            egui::pos2(area.left() - 6.0, y(v)),
            egui::Align2::RIGHT_CENTER,
            crate::hour_steps::tick_label(q == SeriesKind::Rate, v, step),
            egui::FontId::proportional(11.0),
            pal.text_secondary,
        );
    }
    // The unit on its own line over the value axis.
    painter.text(
        egui::pos2(area.left() - 6.0, area.top() - crate::hour_steps::UNIT_H),
        egui::Align2::RIGHT_CENTER,
        complication::unit_head(q),
        egui::FontId::proportional(11.0),
        pal.text_secondary,
    );
    let colour = crate::steady::series_colour(q, pal);
    let quiet = egui::Stroke::new(1.0_f32, pal.text_secondary);
    // The Offs joined, under the points: through where On would sit, as a
    // break the time axis leaves out bends the line there (#4391).
    if let ([(ta, a), (tb, _), (tc, c)], Some(change)) = (&figs[..], change) {
        painter.extend(egui::Shape::dashed_line(
            &[
                egui::pos2(x(*ta), y(a.value)),
                egui::pos2(x(*tb), y(change.off.value)),
                egui::pos2(x(*tc), y(c.value)),
            ],
            quiet,
            DASH,
            DASH_GAP,
        ));
    }
    if let (Some(c), Some(&(t_on, on))) = (change, figs.get(1)) {
        let ring = egui::pos2(x(t_on), y(c.off.value));
        painter.circle(ring, RING_R, pal.card, quiet);
        let (a, b) = (y(c.off.value), y(on.value));
        let r = x(t_on) + BRACKET;
        painter.line_segment([egui::pos2(r - 3.0, a), egui::pos2(r, a)], quiet);
        painter.line_segment([egui::pos2(r, a), egui::pos2(r, b)], quiet);
        painter.line_segment([egui::pos2(r - 3.0, b), egui::pos2(r, b)], quiet);
    }
    for &(t, f) in &figs {
        let p = egui::pos2(x(t), y(f.value));
        if let Some(e) = f.se {
            let (a, b) = (
                egui::pos2(p.x, y(f.value + e)),
                egui::pos2(p.x, y(f.value - e)),
            );
            painter.line_segment([a, b], egui::Stroke::new(BAR_W, colour));
        }
        painter.circle(p, DOT_R, colour, egui::Stroke::new(1.5_f32, pal.card));
    }
}

/// A plot's value scale over `values` (each figure with its ± and where
/// On would sit), `h` points tall with labels `label_h` high: its ends,
/// the step its grid lines fall on and the rounder step labelled, as
/// `(lo, hi, base, step)`; none without values.
fn value_scale(
    q: SeriesKind,
    mut values: Vec<f64>,
    h: f32,
    label_h: f32,
) -> Option<(f64, f64, f64, f64)> {
    if let (Some(&a), Some(&b)) = (
        values.iter().min_by(|a, b| a.total_cmp(b)),
        values.iter().max_by(|a, b| a.total_cmp(b)),
    ) {
        // At least five places of the figure, about the middle.
        let least = f64::from(MIN_SPAN_PLACES) * 10f64.powi(-(q.digits() as i32));
        let mid = (a + b) / 2.0;
        values.extend([mid - least / 2.0, mid + least / 2.0]);
    }
    let (lo, hi) = chart_scale::data_range(&values)?;
    let (lo, hi, base) = chart_scale::round_ends(lo, hi);
    let mut step = base;
    // A rounder step where the labels would touch: at least two labels'
    // height apart (Hugh on #1799).
    while step < hi - lo && (step / (hi - lo)) as f32 * h < 2.0 * label_h {
        step = chart_scale::round_step(step + step);
    }
    // Ends on the rounder step where fewer than two of its lines would
    // fall between them, so the scale always reads at two labels at
    // least (#2129: one "230" alone said nothing of the scale).
    if marks_between(lo, hi, step) < 2 {
        let (lo, hi, step) = chart_scale::round_ends_at(lo, hi, step);
        return Some((lo, hi, step, step));
    }
    Some((lo, hi, base, step))
}

/// How many whole steps of `step` lie from `lo` to `hi`, ends included.
fn marks_between(lo: f64, hi: f64, step: f64) -> i64 {
    let first = (lo / step - 1e-9).ceil() as i64;
    let last = (hi / step + 1e-9).floor() as i64;
    (last - first + 1).max(0)
}

/// One part of the key under the plots: its mark and its words.
#[derive(Clone, Copy)]
enum KeyMark {
    Dot,
    Dash,
    Ring,
    Bracket,
}

/// The key's parts, in the order they drop from the end when the row has
/// no room (Hugh's spec, mock version 8).
const KEY: [(KeyMark, &str); 4] = [
    (KeyMark::Dot, "Each stretch"),
    (KeyMark::Dash, "Offs joined"),
    (KeyMark::Ring, "Where On would sit with it off"),
    (KeyMark::Bracket, "The difference"),
];

/// Which row each of the key's parts sits on, each `widths` wide with
/// [`KEY_GAP`] between, in `room`: whole parts only, a part that won't
/// fit going to the next row, never cut (Hugh).
fn key_rows(widths: &[f32], room: f32) -> Vec<usize> {
    let (mut row, mut used) = (0, 0.0);
    widths
        .iter()
        .map(|&w| {
            if used > 0.0 && used + KEY_GAP + w > room {
                row += 1;
                used = 0.0;
            }
            used += if used > 0.0 { KEY_GAP } else { 0.0 } + w;
            row
        })
        .collect()
}

/// The key's words laid out, and the row each part sits on in `room`:
/// a stretch's words name its bar only where a ± `bars` is drawn (Hugh).
fn key_layout(
    ui: &egui::Ui,
    room: f32,
    bars: bool,
) -> (Vec<std::sync::Arc<egui::Galley>>, Vec<usize>) {
    let pal = theme::pal(ui);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galleys: Vec<_> = KEY
        .iter()
        .map(|&(mark, words)| {
            let words = match mark {
                KeyMark::Dot if bars => format!("{words} (bar: its ±)"),
                _ => words.to_string(),
            };
            ui.painter()
                .layout_no_wrap(words, font.clone(), pal.text_secondary)
        })
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|g| KEY_MARK_W + g.size().x).collect();
    let rows = key_rows(&widths, room);
    (galleys, rows)
}

/// The key's height in `room`: a row for each its parts take.
fn key_height(ui: &egui::Ui, room: f32, bars: bool) -> f32 {
    let rows = key_layout(ui, room, bars).1;
    ui.text_style_height(&egui::TextStyle::Body) * rows.last().map_or(1, |r| r + 1) as f32
}

/// The key under the plots, for all three, from the plot titles' left
/// edge: every part whole, onto a second row where one row has no room.
fn plot_key(ui: &mut egui::Ui, bars: bool) {
    let pal = theme::pal(ui);
    let mark_w = KEY_MARK_W;
    let (galleys, rows) = key_layout(ui, ui.available_width(), bars);
    let h = ui.text_style_height(&egui::TextStyle::Body);
    let n_rows = rows.last().map_or(1, |r| r + 1);
    let (area, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), h * n_rows as f32),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    let quiet = egui::Stroke::new(1.0_f32, pal.text_secondary);
    let mut left = area.left();
    let mut last_row = 0;
    for (((mark, _), galley), row) in KEY.iter().zip(galleys).zip(rows) {
        if row != last_row {
            (left, last_row) = (area.left(), row);
        }
        let cy = area.top() + h * (row as f32 + 0.5);
        let c = egui::pos2(left + RING_R + 1.0, cy);
        match mark {
            KeyMark::Dot => {
                painter.line_segment([c - Vec2::new(0.0, 5.0), c + Vec2::new(0.0, 5.0)], quiet);
                painter.circle_filled(c, DOT_R - 1.0, pal.text_secondary);
            }
            KeyMark::Dash => {
                painter.line_segment([c - Vec2::new(5.0, 0.0), c - Vec2::new(1.5, 0.0)], quiet);
                painter.line_segment([c + Vec2::new(1.5, 0.0), c + Vec2::new(5.0, 0.0)], quiet);
            }
            KeyMark::Ring => {
                painter.circle(c, RING_R, pal.card, quiet);
            }
            KeyMark::Bracket => {
                let (a, b) = (c - Vec2::new(0.0, 5.0), c + Vec2::new(0.0, 5.0));
                painter.line_segment([a - Vec2::new(3.0, 0.0), a], quiet);
                painter.line_segment([a, b], quiet);
                painter.line_segment([b - Vec2::new(3.0, 0.0), b], quiet);
            }
        }
        let w = galley.size().x;
        let at = egui::pos2(left + mark_w, cy - galley.size().y / 2.0);
        painter.galley(at, galley, pal.text_secondary);
        left += mark_w + w + KEY_GAP;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key keeps every part whole, wrapping one that won't fit.
    #[test]
    fn the_key_wraps_whole_parts() {
        let widths = [100.0, 50.0, 80.0, 40.0];
        assert_eq!(key_rows(&widths, 1000.0), [0, 0, 0, 0]);
        assert_eq!(key_rows(&widths, 100.0 + KEY_GAP + 50.0), [0, 0, 1, 1]);
        assert_eq!(key_rows(&widths, 90.0), [0, 1, 2, 3]);
    }

    /// The axis steps come from the app's one ladder, in whole seconds.
    #[test]
    fn the_time_axis_steps_through_the_apps_ladder() {
        assert_eq!(time_step(180.0), 30.0);
        assert_eq!(time_step(400.0), 120.0);
        assert!(theme::TIME_STEPS.contains(&time_step(5000.0)));
    }

    /// However a stretch's figure and the plot's height fall, its scale
    /// reads at two labels at least (#2129: an amplitude of 231° on a
    /// short plot read at one "230" alone).
    #[test]
    fn every_scale_reads_at_two_labels_at_least() {
        for q in [
            SeriesKind::Amplitude,
            SeriesKind::Rate,
            SeriesKind::BeatError,
        ] {
            for k in 0..400 {
                let v = 0.37 * f64::from(k) - 20.0;
                for e in [0.0, 0.05, 1.5] {
                    for h in [40.0, 70.0, 90.0, 160.0] {
                        let (lo, hi, base, step) =
                            value_scale(q, vec![v - e, v + e], h, 13.0).expect("a scale");
                        assert!(
                            marks_between(lo, hi, step) >= 2,
                            "{q:?} {v} ± {e} on {h} pt: {lo} to {hi} by {step}"
                        );
                        assert!(lo <= v - e && hi >= v + e, "{q:?} {v}: {lo} to {hi}");
                        assert!(base <= step, "{base} {step}");
                    }
                }
            }
        }
    }

    /// The about text writes Settle and Each Stretch as their fields do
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
