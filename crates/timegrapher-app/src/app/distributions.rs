//! The Distributions pane: how each reading's values spread over the take.

use super::result_keys::DistRead;
use super::*;
use crate::fact_box::FactBox;
use crate::strength::{self, Grid, Strength};

/// Core's readings for the Distributions pane (#1144): the rate's, and the
/// amplitude and the beat error averaged into them, with the beat error's
/// source ([`timegrapher_core::steadiness::reading_grids`]).
pub(super) type DistReadings = (
    [timegrapher_core::longterm::Grid; 3],
    core_session::BeatErrorSelection,
);

/// The width kept for the shares up the side of a distribution's plot.
const SIDE_AXIS_W: f32 = 44.0;
/// A distribution's words with too few readings while listening: more
/// are to come.
const TOO_FEW_YET: &str = "Not enough readings yet";
/// Its words once the sound is over, when no more will come (#2123).
const TOO_FEW: &str = "Not enough readings";

/// What a distribution's plot rests on (#2171): the reading and how it
/// is shown, the take's [`Revision`], the position counted, Average
/// Over, core's readings and how far they reach, how many 2 s rates and
/// amplitude windows and which breaks the take has, and its changes of
/// position and settlings, which a reading's position is tested on, and
/// the stretches heard no watch in, which the 2 s values leave out. Any
/// change works the plot out again; while listening, each new 2 s
/// stretch does. The breaks and positions are kept whole: listening adds
/// a break (a jump) with no [`Revision`] moved.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PlotKey {
    reading: SeriesKind,
    short: bool,
    cumulative: bool,
    rev: Revision,
    position: Position,
    average: u64,
    readings: Option<(DistKey, u64)>,
    rates: usize,
    windows: usize,
    breaks: Vec<f64>,
    stretches: Vec<(f64, Position)>,
    settles: Vec<(f64, f64)>,
    /// The stretches the 2 s values leave out: those no reading hears a
    /// watch in (#2480), and those at another beat rate (#3450).
    pub(super) unheard: Vec<(f64, f64)>,
    /// A run turned through positions: its visits, which say which 2 s
    /// values count ([`TimegrapherApp::current_runs`]).
    visits: Option<(usize, u64)>,
}

/// A distribution's plot as worked out for its [`PlotKey`]: core's
/// distribution of the values, how many there were, the beat error's
/// source, and the points drawn, on the scale's span.
#[derive(Debug)]
pub(super) struct DistPlot {
    key: PlotKey,
    n: usize,
    kind: timegrapher_core::distribution::Kind,
    source: Option<core_session::BeatErrorSelection>,
    d: Option<timegrapher_core::distribution::Distribution>,
    pts: Vec<[f64; 2]>,
}

/// What the Distributions pane keeps between frames: the 2 s rates, and
/// each reading's plot as last worked out.
#[derive(Debug, Default)]
pub(super) struct DistState {
    pub(super) rate_2s: RateTwoS,
    plots: [Option<std::sync::Arc<DistPlot>>; 3],
}

/// A reading's colour on the charts, the strip and here.
fn series_color(reading: SeriesKind, pal: &theme::Palette) -> Color32 {
    match reading {
        SeriesKind::Rate => pal.trace_rate,
        SeriesKind::Amplitude => pal.trace_amplitude,
        SeriesKind::BeatError => pal.trace_beat_error,
    }
}

/// `pts` as drawn on `t`'s frame over the plot's own bounds (`x` and
/// `y`, its default bounds, which it keeps: no zoom or drag), less any
/// within half a point of the one kept before it, the last always kept.
/// A long take's tens of thousands of values lie that close along the
/// curve, and drawing each made every frame crawl (#2171); what shows is
/// the same. The bounds are the plot's own rather than `t`'s, which on
/// the frame the values change are still the last frame's.
fn on_screen(
    pts: &[[f64; 2]],
    t: &egui_plot::PlotTransform,
    (x, y): ([f64; 2], [f64; 2]),
) -> Vec<[f64; 2]> {
    let bounds = egui_plot::PlotBounds::from_min_max([x[0], y[0]], [x[1], y[1]]);
    let t = egui_plot::PlotTransform::new(*t.frame(), bounds, egui::Vec2b::new(false, false));
    let at = |p: &[f64; 2]| t.position_from_point(&egui_plot::PlotPoint::new(p[0], p[1]));
    let mut kept: Vec<[f64; 2]> = Vec::new();
    let mut last: Option<egui::Pos2> = None;
    for (i, p) in pts.iter().enumerate() {
        let here = at(p);
        let near = last.is_some_and(|l| (here - l).length() < ON_SCREEN_PT);
        if !near || i + 1 == pts.len() {
            kept.push(*p);
            last = Some(here);
        }
    }
    kept
}

/// How close two values' points are drawn before only the first is, pt.
const ON_SCREEN_PT: f32 = 0.5;

impl TimegrapherApp {
    pub(super) fn histogram_settings(&mut self, ui: &mut egui::Ui) {
        theme::tool_choice(
            ui,
            "Show",
            "The values on probability paper, or their cumulative share",
            &mut self.bench.panes_view.hist_cumulative,
            &[
                (
                    false,
                    Icon::ProbLine,
                    "Probability",
                    "Each value against its rank on a scale of standard deviations: \
                             one steady state falls on the dashed straight line, two states \
                             draw two lines joined by a bend",
                ),
                (
                    true,
                    Icon::SCurve,
                    "Cumulative",
                    "The share of values at or below each value: one state rises in \
                             one steep stretch, two states rise twice with a flatter stretch \
                             between",
                ),
            ],
        );
        theme::tool_choice(
            ui,
            "Values",
            "What the distributions count",
            &mut self.bench.panes_view.hist_readings,
            &[
                (
                    true,
                    Icon::Bucket,
                    "Readings",
                    "The readings, each averaged over Average Over, as on the charts \
                             and the strip, one per Average Over so that no two share beats: \
                             states lasting longer than that stand out clearly",
                ),
                (
                    false,
                    Icon::TwoSeconds,
                    "2 s",
                    "Each 2 seconds of beats, the finest the app measures: catches \
                             quicker changes, with more scatter",
                ),
            ],
        );
    }

    /// The runs in the position the watch is in now, joined
    /// ([`Session::current_runs`]); the readings, the 2 s values and the
    /// steadiness tests leave out each stretch in them heard no watch in.
    /// A run turned through positions on a stand counts every visit after
    /// its Settle ([`timegrapher_core::power_reserve::cycle::measured`]),
    /// whichever position the card now names: live, stopped and reopened
    /// alike (Walter 217 on #3179), and never a turn or its Settle (#3180).
    pub(super) fn current_runs(&self) -> timegrapher_core::take_context::Stretches<Position> {
        let Some(visits) = self.reserve_visits() else {
            return self.bench.session.current_runs(self.bench.take.position);
        };
        let end = self
            .bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.duration_s());
        let read = timegrapher_core::power_reserve::cycle::measured(visits, end);
        timegrapher_core::take_context::Stretches {
            at: vec![self.bench.take.position; read.len()],
            read,
            holes: Vec::new(),
        }
    }

    /// The 2-second stretches of amplitude and beat error in the position
    /// the watch is in now, settled: core's one rule for which windows a
    /// stretch takes ([`core_session::stretch_windows`], #636), so none
    /// overlaps a masked stretch or reaches across a break, as the
    /// readings do. Only where a watch is heard, as `series` reads them:
    /// none reaches into a stretch no reading hears one in (#2480).
    pub(super) fn position_windows(&self) -> Vec<&timegrapher_core::amplitude::AmplitudeWindow> {
        let Some(live) = self.engine_shown() else {
            return Vec::new();
        };
        let cuts = live.cuts();
        let runs = self.current_runs();
        // None reaching into a hole in a run or a stretch heard no watch
        // in, as a mask leaves none (#1156).
        let left_out = core_session::with_holes(&runs.holes, &self.unheard());
        runs.read
            .iter()
            .flat_map(|&(a, b)| {
                core_session::stretch_windows(&cuts, live.amplitude_windows(), a, b)
            })
            .filter(|w| !core_session::window_in_mask(&left_out, w))
            .collect()
    }

    /// The Distributions pane: a plot for each reading shown, one above
    /// the other, sharing the pane's height.
    pub(super) fn distributions_pane(&mut self, ui: &mut egui::Ui) {
        let shown = self.bench.panes_view.dist_series;
        // The 2 s beat errors need them too, for whether the sign turns
        // over ([`Self::hist_values`]).
        if self.bench.panes_view.hist_readings || shown[SeriesKind::BeatError as usize] {
            self.update_dist_readings(Some(ui.ctx()));
        } else {
            self.settle_chance(Some(ui.ctx()));
        }
        self.note_need(ui, Pane::Distributions, DIST_MIN_H);
        let mut boxes = Vec::new();
        stacked(ui, shown, (DIST_MIN_H, true), |ui, k, no_room| {
            boxes.extend(self.histogram_with(ui, k, no_room));
        });
        crate::fact_box::share_corner(ui.ctx(), &boxes);
    }

    /// How often each value of a reading came up, over the session or the
    /// strip's length: bars, or the cumulative share. With room for it,
    /// as the tests draw it.
    #[cfg(test)]
    pub(super) fn histogram(&mut self, ui: &mut egui::Ui, reading: SeriesKind) {
        self.histogram_with(ui, reading, None);
    }

    /// The 2 s rate values read up to now, none reaching into a stretch
    /// heard no watch in (#2480).
    pub(super) fn refresh_rate_2s(&mut self) {
        let left_out = core_session::with_holes(&self.bench.take.masked, &self.unheard());
        let mut read = std::mem::take(&mut self.bench.panes_view.dist.rate_2s);
        let stopped = self.stopped_take().is_some();
        if read.stopped != stopped {
            read = RateTwoS {
                stopped,
                ..Default::default()
            };
        }
        match self.engine_shown() {
            Some(live) => read.refresh(live, &left_out),
            None => read = RateTwoS::default(),
        }
        self.bench.panes_view.dist.rate_2s = read;
    }

    /// A reading's distribution, with what the pane leaves out for want
    /// of room and what to do (`no_room`) in a grey chip under its title.
    /// Its facts box, and the plot as drawn.
    fn histogram_with(
        &mut self,
        ui: &mut egui::Ui,
        reading: SeriesKind,
        no_room: Option<&(String, String)>,
    ) -> Option<(FactBox, egui_plot::PlotTransform)> {
        let pal = theme::pal(ui);
        let short = !self.bench.panes_view.hist_readings;
        if reading == SeriesKind::Rate && short {
            self.refresh_rate_2s();
        }
        let worked = self.dist_plot(reading, short);
        let color = series_color(reading, pal);
        let title = self.dist_title(reading);
        ui.label(theme::caption(&title).color(pal.text_secondary));
        if let Some((what, remedy)) = no_room {
            let short = no_room_short(what);
            theme::chip(
                ui,
                &short,
                &short,
                std::slice::from_ref(remedy),
                ui.available_width(),
            );
        }
        // The beat error's source in a grey chip under it, core's caveats
        // in the chip's hover (#1528).
        if let Some(src) = worked.source.as_ref().and_then(|s| s.beat_error_source) {
            let label = timegrapher_core::session::beat_error_source_label(Some(src));
            let caveats: Vec<String> = worked
                .source
                .iter()
                .flat_map(|s| s.caveats())
                .filter_map(|c| c.long(None))
                .collect();
            theme::chip(ui, label, label, &caveats, ui.available_width());
        }
        let Some(d) = worked.d.as_ref() else {
            ui.label(
                RichText::new(self.too_few_words(short))
                    .small()
                    .color(pal.text_secondary),
            );
            return None;
        };
        let rows = d.fact_rows(worked.kind);
        let shed = timegrapher_core::distribution::Distribution::fact_shed(&rows);
        let facts = facts_box(ui, steady::title(reading), rows, shed);
        let (x_lo, x_hi) = (d.edges[0], d.edges[d.edges.len() - 1]);
        let unit_owned = worked.kind.suffix.to_string();
        let plot_w = f64::from(ui.available_width() - SIDE_AXIS_W);
        let plot = Plot::new(format!("{} Distribution", steady::title(reading)))
            // As short as its share of the pane, rather than spilling out.
            .min_size(Vec2::new(64.0, 24.0))
            .allow_scroll(false)
            .allow_zoom(false)
            .allow_drag(false)
            .allow_axis_zoom_drag(false)
            .allow_boxed_zoom(false)
            .allow_double_click_reset(false)
            .show_x(false)
            .show_y(false)
            .x_axis_formatter(move |m, r| {
                let v = timegrapher_core::figure_text::true_minus(
                    &timegrapher_core::chart_scale::axis_number(m.value, m.step_size),
                );
                theme::clear_of_ends(format!("{v}{unit_owned}"), m.value, r, plot_w)
            })
            .y_axis_min_width(SIDE_AXIS_W)
            .default_x_bounds(x_lo, x_hi);
        Some(if worked.key.cumulative {
            cumulative_plot(ui, plot, (&worked.pts, [x_lo, x_hi]), color, facts)
        } else {
            probability_paper(ui, plot, (&worked, [x_lo, x_hi]), color, facts)
        })
    }

    /// The title line: the series, and the one position counted when the
    /// take has positions, as the toolbar doesn't name it (#1528); none for
    /// a run turned through positions on a stand, which counts every
    /// position's readings ([`Self::counted_position`], Hugh 181 on #3167).
    pub(super) fn dist_title(&self, reading: SeriesKind) -> String {
        match self
            .counted_position()
            .map(|p| p.name_in(self.position_names))
        {
            Some(p) => format!("{} \u{b7} {p} only", steady::title(reading)),
            None => steady::title(reading).to_string(),
        }
    }

    /// What `reading`'s plot is worked out from ([`PlotKey`]).
    pub(super) fn plot_key(&self, reading: SeriesKind, short: bool) -> PlotKey {
        let live = self.engine_shown();
        PlotKey {
            reading,
            short,
            cumulative: self.bench.panes_view.hist_cumulative,
            rev: self.bench.take.rev,
            position: self.bench.take.position,
            average: self.bench.take.average_s.to_bits(),
            readings: self
                .bench
                .results
                .dist_readings
                .as_ref()
                .map(|d| (d.key, d.upto_s.to_bits())),
            rates: self.bench.panes_view.dist.rate_2s.values.len(),
            windows: live.map_or(0, |l| l.amplitude_windows().len()),
            breaks: live.map_or_else(Vec::new, |l| l.breaks().to_vec()),
            stretches: self.bench.session.stretches(),
            settles: self.bench.session.settles(),
            unheard: self.unheard(),
            visits: self.visits_key(),
        }
    }

    /// What a distribution with too few readings says in its plot's
    /// place: the reading cards' wait while they withhold, in their words
    /// ([`Self::cards_unheard`]); else, while listening, or while a plot
    /// of the readings (not the `short` 2 s values, worked out here and
    /// now) waits on them being read ([`Self::dist_readings_current`]),
    /// that more are to come; once the sound is over (stopped, or an
    /// opened take) and they are read, that there are too few, as no more
    /// will come (#2123).
    pub(super) fn too_few_words(&self, short: bool) -> String {
        if let Some((wait, _)) = self.cards_unheard() {
            return wait;
        }
        if self.running() || (!short && !self.dist_readings_current()) {
            TOO_FEW_YET.to_string()
        } else {
            TOO_FEW.to_string()
        }
    }

    /// What the pane's readings are read for: the take's revision, the
    /// position on show and Average Over.
    pub(super) fn dist_key(&self) -> DistKey {
        DistKey {
            rev: self.bench.take.rev,
            position: self.bench.take.position,
            average: self.bench.take.average_s.to_bits(),
            visits: self.visits_key(),
        }
    }

    /// A run turned through positions, for the keys of what is read of
    /// it: how many visits, and their times summed (bits), so it is read
    /// again when its visits come to light or change, not as each block of
    /// sound comes (Norm 210 on #3179).
    fn visits_key(&self) -> Option<(usize, u64)> {
        self.reserve_visits().map(|v| {
            let at: f64 = (v.iter().filter(|v| v.counts()))
                .map(|v| v.from_s + v.to_s.unwrap_or(0.0))
                .sum();
            (v.len(), at.to_bits())
        })
    }

    /// Whether the pane's readings are read for the take as it now is: no
    /// job reading them again, and the readings kept for this [`DistKey`].
    /// Until then more may come (Trevor 189 on #2782). The trend needn't be
    /// asked: its key (revision, Average Over) is part of the `DistKey`,
    /// and readings are read only while the trend is current.
    fn dist_readings_current(&self) -> bool {
        let key = self.dist_key();
        let results = &self.bench.results;
        results.dist_job.is_none() && results.dist_readings.as_ref().is_some_and(|d| d.key == key)
    }

    /// `reading`'s plot, worked out again only when what it rests on
    /// changes ([`PlotKey`]): a long take's every 2 s stretch, collected,
    /// sorted and placed afresh each frame, made the app crawl (#2171).
    fn dist_plot(&mut self, reading: SeriesKind, short: bool) -> std::sync::Arc<DistPlot> {
        let key = self.plot_key(reading, short);
        let i = reading as usize;
        if let Some(p) = self.bench.panes_view.dist.plots[i]
            .as_ref()
            .filter(|p| p.key == key)
        {
            return p.clone();
        }
        let worked = std::sync::Arc::new(self.work_out_plot(key));
        self.bench.panes_view.dist.plots[i] = Some(worked.clone());
        worked
    }

    /// A distribution's plot, worked out from the values `key` names.
    fn work_out_plot(&self, key: PlotKey) -> DistPlot {
        use timegrapher_core::{distribution as dist, histogram as hist};
        let (values, kind, _, label, source) =
            self.hist_values(key.reading, key.short, &theme::DARK);
        let step = if label == "2 s" {
            dist::STRETCH_S
        } else {
            self.bench.take.average_s
        };
        let d = dist::distribution(&values, kind, label, step);
        let pts = d.as_ref().map_or_else(Vec::new, |d| {
            let (x_lo, x_hi) = (d.edges[0], d.edges[d.edges.len() - 1]);
            let inside = |x: f64| x >= x_lo && x <= x_hi;
            if key.cumulative {
                // The share of values at or below each value, as a step
                // line.
                let mut pts: Vec<[f64; 2]> = Vec::new();
                for [x, q] in hist::ecdf(&values).into_iter().filter(|p| inside(p[0])) {
                    if let Some(&[_, prev]) = pts.last() {
                        pts.push([x, prev]);
                    }
                    pts.push([x, q * 100.0]);
                }
                pts
            } else {
                hist::probability_plot(&values)
                    .into_iter()
                    .filter(|p| inside(p[0]))
                    .collect()
            }
        });
        DistPlot {
            key,
            n: values.len(),
            kind,
            source,
            d,
            pts,
        }
    }

    /// Keeps core's readings for the pane ([`DistReadings`]) up to date
    /// with the take, the position on show and Average Over: read over what
    /// the steadiness tests read ([`Self::steady_read`] of the position's
    /// runs), each stretch no reading hears a watch in left
    /// out and cut at both ends, in the background with `ctx`, the last
    /// ones showing until the next are ready, or here and now without.
    /// While listening they are read again once a new reading can have
    /// come. What is heard rests on the readings at the Average Over, so
    /// none is read on readings not yet read again (#2480).
    pub(super) fn update_dist_readings(&mut self, ctx: Option<&egui::Context>) {
        self.settle_chance(ctx);
        let key = self.dist_key();
        if self
            .bench
            .results
            .dist_job
            .as_ref()
            .is_some_and(|j| j.key != key)
        {
            self.bench.results.dist_job = None;
        }
        if self
            .bench
            .results
            .dist_readings
            .as_ref()
            .is_some_and(|d| d.key != key)
        {
            self.bench.results.dist_readings = None;
        }
        if let Some(j) = &self.bench.results.dist_job {
            match j.got.try_recv() {
                Ok(got) => {
                    self.bench.results.dist_readings = Some(DistRead {
                        key: j.key,
                        upto_s: j.upto_s,
                        got,
                    });
                    self.bench.results.dist_job = None;
                }
                Err(TryRecvError::Disconnected) => self.bench.results.dist_job = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        let runs = self.heard_runs();
        let clock = self.take_rate_clock().cloned();
        // A position's runs joined end to end are on the take's clock; a
        // run turned through positions is read on the take's own time.
        let joined = self.counted_position().is_some();
        let Some(live) = self.engine_shown() else {
            return;
        };
        let dur = steady::joined_duration(
            &runs.read,
            live.duration_s(),
            clock.as_ref().filter(|_| joined),
        );
        let due = self
            .bench
            .results
            .dist_readings
            .as_ref()
            .is_none_or(|d| dur - d.upto_s >= self.bench.take.average_s);
        if self.bench.results.dist_job.is_some() || !due || !self.trend_current() {
            return;
        }
        // A run turned through positions: what its Steadiness tests read,
        // the whole take on its own time with what the run leaves out cut
        // as masks are (#3163), so live, stopped and opened alike.
        let visits = self.reserve_visits().map(<[_]>::to_vec);
        let Some(input) = self.steady_input(visits, clock, joined) else {
            return;
        };
        let r = self.bench.take.average_s;
        let read = move || {
            let (clock, breaks) = (input.clock.as_ref(), &input.breaks);
            timegrapher_core::steadiness::reading_grids(&input.log, clock, breaks, r)
        };
        match ctx {
            Some(ctx) => {
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(read());
                    ctx.request_repaint();
                });
                self.bench.results.dist_job = Some(DistRead {
                    key,
                    upto_s: dur,
                    got: rx,
                });
            }
            None => {
                self.bench.results.dist_readings = Some(DistRead {
                    key,
                    upto_s: dur,
                    got: read(),
                })
            }
        }
    }

    /// The values of `reading` a distribution counts, in the position the
    /// watch is in now: each 2 s stretch (`short`) or one reading per
    /// averaging time. With them, the scale they are on, their colour and
    /// what each value is.
    pub(super) fn hist_values(
        &self,
        reading: SeriesKind,
        short: bool,
        pal: &theme::Palette,
    ) -> (
        Vec<f64>,
        timegrapher_core::distribution::Kind,
        Color32,
        &'static str,
        Option<core_session::BeatErrorSelection>,
    ) {
        // Only the position the watch is in now: values from another
        // position are a different measurement. A run turned through
        // positions counts its measured visits ([`Self::current_runs`]).
        let in_position = self
            .bench
            .session
            .in_position_test(self.bench.take.position);
        let measured = self
            .reserve_visits()
            .is_some()
            .then(|| self.current_runs().read);
        let inside = |t: f64| match &measured {
            Some(runs) => runs.iter().any(|&(a, b)| a <= t && t <= b),
            None => in_position(t),
        };
        let color = series_color(reading, pal);
        // The readings, one per Average Over so that no two share beats:
        // core's, as `timegrapher series` counts them (#1144).
        let core = self.bench.results.dist_readings.as_ref().map(|d| &d.got.0);
        let readings = |i: usize| -> Vec<f64> {
            core.map_or_else(Vec::new, |g| {
                g[i].y.iter().copied().filter(|v| v.is_finite()).collect()
            })
        };
        use timegrapher_core::distribution::{AMPLITUDE, BEAT_ERROR, RATE};
        let clock = self.take_rate_clock();
        match reading {
            SeriesKind::Rate if short => (
                self.bench
                    .panes_view
                    .dist
                    .rate_2s
                    .values
                    .iter()
                    .filter(|&&(a, _)| inside(a + RateTwoS::STEP_S) && inside(a + 1e-6))
                    .map(|&(a, v)| clock.map_or(v, |c| c.correct_rate(v, a, a + RateTwoS::STEP_S)))
                    .collect(),
                RATE,
                color,
                "2 s",
                None,
            ),
            SeriesKind::Rate => (readings(0), RATE, pal.trace_rate, "readings", None),
            SeriesKind::Amplitude if short => (
                self.position_windows()
                    .iter()
                    .filter_map(|w| w.mean())
                    .collect(),
                AMPLITUDE,
                color,
                "2 s",
                None,
            ),
            SeriesKind::Amplitude => (readings(1), AMPLITUDE, color, "readings", None),
            SeriesKind::BeatError => {
                let selected = self.hist_beat_errors(short);
                // As sizes where core found that the sign turns over across
                // a cut in the take, as `timegrapher series` counts them.
                let dist = self.bench.results.dist_readings.as_ref();
                let turned = dist.is_some_and(|d| d.got.1.turned);
                let values = if short {
                    let size = |v: f64| if turned { v.abs() } else { v };
                    selected.values.iter().map(|(_, v)| size(*v)).collect()
                } else {
                    readings(2)
                };
                (
                    values,
                    BEAT_ERROR,
                    color,
                    if short { "2 s" } else { "readings" },
                    Some(selected),
                )
            }
        }
    }
    fn hist_beat_errors(&self, short: bool) -> core_session::BeatErrorSelection {
        if short {
            // Read for the take's escapement (#2313): never the drop on a
            // co-axial.
            let escapement = self
                .bench
                .recording
                .live
                .as_ref()
                .map(|l| l.config().analysis.amplitude.escapement)
                .unwrap_or_default();
            return core_session::select_window_beat_errors(self.position_windows(), escapement);
        }
        // The source core chose over the windows the readings are made
        // of, with its caveats.
        self.bench.results.dist_readings.as_ref().map_or_else(
            || core_session::select_beat_errors(std::iter::empty()),
            |d| d.got.1.clone(),
        )
    }
}

/// A distribution as the share of values at or below each value, as a step
/// line (`pts`, worked out in [`TimegrapherApp::work_out_plot`]).
fn cumulative_plot(
    ui: &mut egui::Ui,
    plot: Plot<'_>,
    (pts, x): (&[[f64; 2]], [f64; 2]),
    color: Color32,
    mut facts: FactBox,
) -> (FactBox, egui_plot::PlotTransform) {
    let pal = theme::pal(ui);
    let grid = Grid::new(value_grid, |g| theme::even_grid(g, 30.0, &[]));
    let r = grid
        .on(plot)
        .y_axis_formatter(|m, _| {
            if m.value < -1e-9 || m.value > 100.0 + 1e-9 {
                String::new()
            } else {
                format!("{}%", m.value.abs())
            }
        })
        .default_y_bounds(0.0, 100.0)
        .show(ui, |p| {
            grid.draw(p, pal);
            let pts = on_screen(pts, p.transform(), (x, [0.0, 100.0]));
            facts.plot_h = p.transform().frame().height();
            facts.tops = pts.clone();
            p.add(facts.clone());
            p.line(
                Line::new("share at or below", pts)
                    .color(color)
                    .width(1.8_f32),
            );
        });
    shed_hover(&r, &facts);
    (facts, r.transform)
}

/// A distribution on probability paper: the share at or below each value
/// on a scale of standard deviations, labelled in percent, with the line
/// one steady state would follow.
fn probability_paper(
    ui: &mut egui::Ui,
    plot: Plot<'_>,
    (worked, x): (&DistPlot, [f64; 2]),
    color: Color32,
    mut facts: FactBox,
) -> (FactBox, egui_plot::PlotTransform) {
    use timegrapher_core::histogram as hist;
    let pal = theme::pal(ui);
    let normal_line = worked.d.as_ref().and_then(|d| d.normal_line);
    let z_top = hist::normal_quantile(1.0 - 0.5 / worked.n.max(2) as f64).min(3.3) + 0.25;
    let line = normal_line.map(|l| {
        vec![
            [l.centre - l.spread * z_top, -z_top],
            [l.centre + l.spread * z_top, z_top],
        ]
    });
    let grid = Grid::new(value_grid, move |g: egui_plot::GridInput| {
        probability_grid(8.0 / g.base_step_size, z_top)
    });
    let r = grid
        .on(plot)
        .y_axis_formatter(|m, _| {
            PROBABILITY_MARKS
                .iter()
                .find(|&&(pc, _)| (hist::normal_quantile(pc / 100.0) - m.value).abs() < 1e-6)
                .map_or(String::new(), |&(_, label)| label.to_string())
        })
        .default_y_bounds(-z_top, z_top)
        .show(ui, |p| {
            grid.draw(p, pal);
            let pts = on_screen(&worked.pts, p.transform(), (x, [-z_top, z_top]));
            facts.plot_h = p.transform().frame().height();
            facts.tops = pts.clone();
            p.add(facts.clone());
            // The line one steady state would follow: a call-out, dashed.
            if let Some(l) = line {
                let s = strength::stroke(Strength::CallOut, pal);
                p.line(
                    Line::new("one steady state", l)
                        .color(s.color)
                        .style(LineStyle::dashed_loose())
                        .width(s.width),
                );
            }
            p.points(
                Points::new("values", pts)
                    .color(color)
                    .radius(1.6_f32)
                    .filled(true),
            );
        });
    shed_hover(&r, &facts);
    (facts, r.transform)
}

/// The rows a short plot's facts box leaves out, in a hover over the
/// box: every row, so nothing it sheds is lost (Hugh, #1528).
fn shed_hover(r: &egui_plot::PlotResponse<()>, facts: &FactBox) {
    let (shown, rect) = facts.layout_shared(&r.response.ctx, &r.transform);
    if shown.len() == facts.rows.len() || shown.is_empty() {
        return;
    }
    let over = r.response.hover_pos().is_some_and(|p| rect.contains(p));
    if over {
        let words: Vec<String> = facts
            .rows
            .iter()
            .map(|(n, v)| format!("{n}: {v}"))
            .collect();
        r.response.clone().on_hover_text(words.join("\n"));
    }
}

/// A series' facts box in the top left of its plot, which a rising
/// curve leaves clear: core's rows ([`Distribution::fact_rows`],
/// #1528), moving to the right or shedding rows in core's order
/// ([`Distribution::fact_shed`]) where the values run under it.
///
/// [`Distribution::fact_shed`]: timegrapher_core::distribution::Distribution::fact_shed
///
/// [`Distribution::fact_rows`]: timegrapher_core::distribution::Distribution::fact_rows
fn facts_box(ui: &egui::Ui, name: &str, rows: Vec<(String, String)>, shed: Vec<usize>) -> FactBox {
    FactBox::plain(ui, "distribution facts", name, rows, shed)
}

/// Probability paper's share marks, `px` points to one standard
/// deviation, up to `z_top`: from 50% outwards, leaving out a share
/// whose label would crowd the one before it. Where that leaves out 1%
/// and 99%, those and 50% alone (Hugh, #1528), or 50% alone where they
/// don't fit. The marks kept are [`LABEL_GAP`] apart at least.
fn probability_grid(px: f64, z_top: f64) -> Vec<GridMark> {
    use timegrapher_core::histogram as hist;
    let z = |pc: f64| hist::normal_quantile(pc / 100.0);
    let mut kept: Vec<f64> = Vec::new();
    for &(pc, _) in &PROBABILITY_MARKS[5..] {
        let at = z(pc);
        if at <= z_top
            && kept
                .last()
                .is_none_or(|&k| (at - k) * px >= f64::from(LABEL_GAP))
        {
            kept.push(at);
        }
    }
    let z99 = z(99.0);
    if z99 <= z_top && !kept.contains(&z99) {
        kept = if z99 * px >= f64::from(LABEL_GAP) {
            vec![0.0, z99]
        } else {
            vec![0.0]
        };
    }
    // egui_plot labels a mark only where its step spans 20 pt or more,
    // faint up to 30: the plot's whole height, as the gaps are kept here.
    let step_size = 2.0 * z_top;
    kept.iter()
        .flat_map(|&z| if z == 0.0 { vec![z] } else { vec![z, -z] })
        .map(|value| GridMark { value, step_size })
        .collect()
}

/// The least room between two share labels up probability paper,
/// points: more than egui_plot's least for a y label, 20.
const LABEL_GAP: f32 = 22.0;

/// A distribution's value axis: every grid line and label alike, at
/// least 80 points apart.
fn value_grid(g: egui_plot::GridInput) -> Vec<GridMark> {
    theme::even_grid(g, 80.0, &[])
}

/// The rate over each 2 seconds of beats, on a grid from the first beat,
/// worked out on as beats arrive: (start, s/d), on the card's clock as it
/// runs ([`TimegrapherApp::hist_values`] corrects it). Whatever it was worked
/// out from is kept, so it starts again when that changes.
#[derive(Debug, Default)]
pub(super) struct RateTwoS {
    /// Read of the take just stopped, not of the live engine, whose beats
    /// differ a little.
    pub(super) stopped: bool,
    first: Option<f64>,
    beats: usize,
    bph: Option<u32>,
    breaks: Vec<f64>,
    masked: Vec<(f64, f64)>,
    /// The next stretch on the grid to work out.
    next: usize,
    pub(super) values: Vec<(f64, f64)>,
}

impl RateTwoS {
    /// Seconds of beats in each value, as the amplitude's stretches.
    pub(super) const STEP_S: f64 = timegrapher_core::distribution::STRETCH_S;

    /// Bring the values up to `live`'s settled beats. None reaches across a
    /// break (a jump or a new position) or into a masked stretch, as no
    /// reading does.
    pub(super) fn refresh(&mut self, live: &LiveAnalyzer, masked: &[(f64, f64)]) {
        let beats = live.beats();
        let first = beats.first().map(|b| b.time);
        // The watch heard last's, also once Auto has let it go (#3836).
        let bph = live.bph_at(live.duration_s());
        if self.first != first
            || self.beats > beats.len()
            || self.bph != bph
            || self.breaks != live.breaks()
            || self.masked != masked
        {
            *self = RateTwoS {
                stopped: self.stopped,
                first,
                bph,
                breaks: live.breaks().to_vec(),
                masked: masked.to_vec(),
                ..Default::default()
            };
        }
        self.beats = beats.len();
        let (Some(t0), Some(bph)) = (first, self.bph) else {
            return;
        };
        self.next = timegrapher_core::distribution::rates_2s(
            beats,
            bph,
            t0,
            self.next,
            &self.breaks,
            &self.masked,
            &mut self.values,
        );
    }
}

#[cfg(test)]
mod source_tests {
    use super::super::tests::hear_all;
    use super::*;

    /// Up a short plot, the share labels thin to 1%, 50% and 99%, each
    /// labelled; a tall one keeps the shares between (Hugh, #1528).
    #[test]
    fn probability_labels_thin_to_the_ends_and_the_middle() {
        use timegrapher_core::histogram::normal_quantile;
        let z99 = normal_quantile(0.99);
        let values = |m: Vec<GridMark>| m.iter().map(|g| g.value).collect::<Vec<_>>();
        assert_eq!(values(probability_grid(14.0, 3.5)), vec![0.0, z99, -z99]);
        // Too short even for 1% and 99%: 50% alone.
        assert_eq!(values(probability_grid(8.0, 3.5)), vec![0.0]);
        let tall = values(probability_grid(60.0, 3.5));
        assert!(
            tall.contains(&normal_quantile(0.9)) && tall.contains(&z99),
            "{tall:?}"
        );
        // Every mark kept is labelled: its step spans the plot.
        assert!(probability_grid(14.0, 3.5)
            .iter()
            .all(|g| g.step_size * 14.0 >= 30.0));
    }

    /// A box short of room flows its rows into two columns, then sheds
    /// core's rows in core's order, never the median or the values off
    /// the scale (Hugh, #1528).
    #[test]
    fn a_short_box_flows_into_two_columns_then_sheds() {
        let v: Vec<f64> = (0..400)
            .map(|i| f64::from(i % 50) * 0.1 + if i % 97 == 0 { 40.0 } else { 0.0 })
            .collect();
        let d = timegrapher_core::distribution::distribution(
            &v,
            timegrapher_core::distribution::RATE,
            "readings",
            10.0,
        )
        .unwrap();
        let rows = d.fact_rows(timegrapher_core::distribution::RATE);
        assert_eq!(rows.len(), 4, "{rows:?}");
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let shed = timegrapher_core::distribution::Distribution::fact_shed(&rows);
                let b = facts_box(ui, "Rate", rows.clone(), shed);
                let at = |h: f32| {
                    egui_plot::PlotTransform::new(
                        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(600.0, h)),
                        egui_plot::PlotBounds::from_min_max([0.0, 0.0], [1.0, 1.0]),
                        egui::Vec2b::new(false, false),
                    )
                };
                let names =
                    |k: Vec<usize>| k.iter().map(|&i| rows[i].0.clone()).collect::<Vec<_>>();
                // Room for four rows: one column.
                let tall = at(100.0);
                assert_eq!(b.shown(&tall).len(), 4);
                let one = b.rect(*tall.frame(), 4);
                // Room for three: all four flow into two columns of two,
                // twice as wide, half as tall.
                let short = at(72.0);
                assert_eq!(b.shown(&short).len(), 4);
                let two = b.rect(*short.frame(), 4);
                assert!(
                    two.width() > 1.9 * (one.width() - 2.0 * crate::fact_box::FACT_PAD),
                    "{one:?} {two:?}"
                );
                assert!(two.height() < one.height(), "{one:?} {two:?}");
                // Room for one: two columns of one keep the median and the
                // values off the scale.
                assert_eq!(names(b.shown(&at(40.0))), ["Median", "Off the scale"]);
            });
        });
    }

    /// Rate, Amplitude and Beat Error alike, at one plot height with the
    /// values running across the plot under where one column of four rows
    /// would reach: each flows its four rows into two columns, clear of
    /// the values, before it sheds any (Walter and Hugh, #1535).
    #[test]
    fn every_series_flows_before_it_sheds() {
        use timegrapher_core::distribution::{self as dist, Distribution};
        let v: Vec<f64> = (0..400)
            .map(|i| f64::from(i % 50) * 0.1 + if i % 97 == 0 { 40.0 } else { 0.0 })
            .collect();
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // Room for every row in one column, as at 1280 by 1300.
                let t = egui_plot::PlotTransform::new(
                    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 100.0)),
                    egui_plot::PlotBounds::from_min_max([0.0, 0.0], [1.0, 1.0]),
                    egui::Vec2b::new(false, false),
                );
                // Values across the whole width, 66 points down: under one
                // column's foot (4 + 2 x 8 + 4 x 16 = 84), below two's (52).
                let y = 1.0 - 66.0 / 100.0;
                let tops: Vec<[f64; 2]> = (0..=100).map(|i| [f64::from(i) / 100.0, y]).collect();
                for kind in [dist::RATE, dist::AMPLITUDE, dist::BEAT_ERROR] {
                    let d = dist::distribution(&v, kind, "readings", 10.0).unwrap();
                    let rows = d.fact_rows(kind);
                    assert_eq!(rows.len(), 4, "{}: {rows:?}", kind.series);
                    let shed = Distribution::fact_shed(&rows);
                    let mut b = facts_box(ui, kind.series, rows, shed);
                    b.tops = tops.clone();
                    let (shown, r) = b.layout(&t);
                    assert_eq!(shown.len(), 4, "{}: {shown:?}", kind.series);
                    assert!(r.height() < 60.0, "{}: one column {r:?}", kind.series);
                    assert!(!b.covers(&t, r, 0.0), "{}: {r:?}", kind.series);
                }
            });
        });
    }

    /// On a short plot whose values run under both top corners, the box
    /// goes whole to a clear bottom corner where a two-row box would have
    /// fitted at the top; and where the values leave room for the median
    /// alone, the count off the scale stays with it (#2186).
    #[test]
    fn a_box_goes_to_the_bottom_before_it_sheds_and_keeps_its_two_rows() {
        use timegrapher_core::distribution::{self as dist, Distribution};
        let v: Vec<f64> = (0..400)
            .map(|i| f64::from(i % 50) * 0.1 + if i % 97 == 0 { 40.0 } else { 0.0 })
            .collect();
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // A point across and a point down to one unit.
                let frame =
                    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 90.0));
                let t = egui_plot::PlotTransform::new(
                    frame,
                    egui_plot::PlotBounds::from_min_max([0.0, -90.0], [1200.0, 0.0]),
                    egui::Vec2b::new(false, false),
                );
                for kind in [dist::RATE, dist::BEAT_ERROR] {
                    let d = dist::distribution(&v, kind, "readings", 10.0).unwrap();
                    let rows = d.fact_rows(kind);
                    let shed = Distribution::fact_shed(&rows);
                    let mut b = facts_box(ui, kind.series, rows.clone(), shed);
                    let run = |from: f32, to: f32, down: f64| {
                        (from as u32..=to as u32).map(move |x| [f64::from(x), -down])
                    };
                    // Under two rows on the left, high on the right.
                    b.tops = run(0.0, 600.0, 45.0)
                        .chain(run(601.0, 1200.0, 20.0))
                        .collect();
                    let (shown, r) = b.layout(&t);
                    assert_eq!(shown.len(), 4, "{}: {shown:?}", kind.series);
                    assert!(
                        r.bottom() > 80.0 && r.right() > 1190.0,
                        "{}: bottom right, {r:?}",
                        kind.series
                    );
                    // Under one row on the left, over a second beside it or
                    // below it, and through both bottom corners.
                    let one = b.rect(frame, 1).right() + 2.0;
                    b.tops = run(0.0, one, 45.0)
                        .chain(run(one, 1200.0, 30.0))
                        .chain(run(0.0, 1200.0, 60.0))
                        .collect();
                    let shown = b.layout(&t).0;
                    let names: Vec<&str> = shown.iter().map(|&i| rows[i].0.as_str()).collect();
                    assert!(
                        names.contains(&"Median") && names.contains(&"Off the scale"),
                        "{}: {names:?}",
                        kind.series
                    );
                }
            });
        });
    }

    /// Two boxes that would each take a corner of their own go together to
    /// the first both their traces leave clear; with no such corner, each
    /// keeps its own (Walter on #3819).
    #[test]
    fn two_boxes_share_a_corner_both_leave_clear() {
        use crate::fact_box::{share_corner, Corner};
        let frame = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 90.0));
        // A point across and a point down to one unit.
        let t = egui_plot::PlotTransform::new(
            frame,
            egui_plot::PlotBounds::from_min_max([0.0, -90.0], [1200.0, 0.0]),
            egui::Vec2b::new(false, false),
        );
        let run = |from: u32, to: u32, down: f64| -> Vec<[f64; 2]> {
            (from..=to).map(|x| [f64::from(x), -down]).collect()
        };
        // High all along; up the right; through the left and the bottom.
        let high = run(0, 1200, 5.0);
        let right = run(900, 1200, 5.0);
        let bottom = [run(0, 300, 5.0), run(0, 1200, 85.0)].concat();
        // Where the boxes go, each drawn last in `was`, if it was.
        let after = |a: &[[f64; 2]], b: &[[f64; 2]], was: [Option<Corner>; 2]| {
            let ctx = egui::Context::default();
            crate::theme::install(&ctx);
            let mut at = Vec::new();
            for _ in 0..3 {
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let both = [("Rate", a, was[0]), ("Amplitude", b, was[1])];
                        let boxes = both.map(|(name, tops, was)| {
                            let rows = ["Median", "Off the scale"]
                                .map(|n| (n.to_string(), "1.0".to_string()));
                            let mut f = facts_box(ui, name, rows.to_vec(), Vec::new());
                            f.tops = tops.to_vec();
                            f.was = was.map(|at| (2, at));
                            (f, t)
                        });
                        share_corner(ctx, &boxes);
                        at = boxes
                            .iter()
                            .map(|(f, t)| {
                                let c = f.layout_shared(ctx, t).1.center();
                                (c.x < 600.0, c.y < 45.0)
                            })
                            .collect();
                    });
                });
            }
            at
        };
        let centres = |a: &[[f64; 2]], b: &[[f64; 2]]| after(a, b, [None; 2]);
        let (top_left, top_right) = ((true, true), (false, true));
        let (bottom_left, bottom_right) = ((true, false), (false, false));
        assert_eq!(centres(&right, &right), [top_left; 2]);
        assert_eq!(centres(&high, &right), [bottom_right; 2]);
        assert_eq!(centres(&right, &high), [bottom_right; 2]);
        assert_eq!(centres(&bottom, &[]), [top_right; 2]);
        assert_eq!(centres(&high, &bottom), [bottom_right, top_right]);
        // A top corner before a bottom one, where both are clear.
        assert_eq!(centres(&run(0, 300, 5.0), &[]), [top_right; 2]);
        // The bottom left, where it is the only one, under a high trace.
        let but_left = [high.clone(), run(900, 1200, 60.0)].concat();
        assert_eq!(centres(&but_left, &[]), [bottom_left; 2]);
        // Boxes that agree stay, though the right, tried first, is clear.
        let emptier_left = [high.clone(), run(900, 1200, 25.0)].concat();
        assert_eq!(centres(&emptier_left, &emptier_left), [bottom_left; 2]);
        // A trace 5 pt over the bottom boxes in two columns: too near to
        // go there, clear enough to stay.
        let near = run(0, 1200, 49.0);
        let was = |at| [Some(Corner::BottomRight), Some(at)];
        assert_eq!(
            after(&high, &near, was(Corner::TopLeft)),
            [bottom_right, top_left]
        );
        assert_eq!(
            after(&high, &near, was(Corner::BottomRight)),
            [bottom_right; 2]
        );
    }

    /// The hover that gives every row is over the box where it is drawn,
    /// in the corner shared, not where it would go alone (Vernon on #3819).
    #[test]
    fn the_hover_is_over_the_box_in_the_shared_corner() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        ctx.all_styles_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });
        // Along the top of the first plot; nothing in the second.
        let high: Vec<[f64; 2]> = (0..=200).map(|i| [f64::from(i) / 200.0, 0.96]).collect();
        let hovered = |right: bool| {
            let mut pointer = None;
            let mut said = false;
            for _ in 0..5 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 300.0),
                    )),
                    events: pointer.map(egui::Event::PointerMoved).into_iter().collect(),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let boxes = [("Rate", high.clone()), ("Amplitude", Vec::new())].map(
                            |(name, tops)| {
                                let rows = ["Readings", "Median", "Middle 80%", "Off the scale"]
                                    .map(|n| (n.to_string(), "1".to_string()));
                                let mut f = facts_box(ui, name, rows.to_vec(), vec![2, 0]);
                                f.tops = tops;
                                let r = Plot::new(name)
                                    .height(42.0)
                                    .show_axes(false)
                                    .default_x_bounds(0.0, 1.0)
                                    .default_y_bounds(0.0, 1.0)
                                    .show(ui, |p| {
                                        f.plot_h = p.transform().frame().height();
                                        p.add(f.clone());
                                    });
                                shed_hover(&r, &f);
                                (f, r.transform)
                            },
                        );
                        crate::fact_box::share_corner(ctx, &boxes);
                        let plot = *boxes[1].1.frame();
                        let x = if right {
                            plot.right() - 20.0
                        } else {
                            plot.left() + 20.0
                        };
                        pointer = Some(egui::pos2(x, plot.center().y));
                    });
                });
                said = out.shapes.iter().any(|c| match &c.shape {
                    egui::Shape::Text(t) => t.galley.text().contains("Middle 80%: 1"),
                    _ => false,
                });
            }
            said
        };
        assert!(hovered(true));
        assert!(!hovered(false));
    }

    /// Drawn in the pane, the boxes of every plot are in one corner, though
    /// the rates run under both of their plot's top corners and the
    /// amplitudes under neither (Walter on #3819).
    #[test]
    fn the_panes_boxes_are_in_one_corner() {
        /// Which plates in `out` with "Median" on them are at their plot's
        /// left, and at its top.
        fn plates(out: &egui::FullOutput) -> Vec<(bool, bool)> {
            let medians = out.shapes.iter().filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "Median" => Some((c.clip_rect, t.pos)),
                _ => None,
            });
            medians
                .filter_map(|(plot, at)| {
                    let plate = out.shapes.iter().find_map(|c| match &c.shape {
                        egui::Shape::Rect(r)
                            if r.corner_radius == crate::fact_box::FACT_RADIUS.into()
                                && c.clip_rect == plot
                                && r.rect.contains(at) =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })?;
                    let from = plate.left_top() - plot.left_top();
                    let to = plot.right_bottom() - plate.right_bottom();
                    Some((from.x < to.x, from.y < to.y))
                })
                .collect()
        }
        let mut app = super::super::tests::synthetic(122.0, 5.0);
        app.bench.panes_view.hist_readings = false;
        app.refresh_rate_2s();
        // Rates piled up at the low end, with a long tail above.
        let tail = (0..4000).map(|i| {
            let u = (f64::from(i) + 0.5) / 4000.0;
            (
                200.0 + 2.0 * f64::from(i),
                5.0 + 0.002 * (1.0 - u).ln().powi(6),
            )
        });
        app.bench.panes_view.dist.rate_2s.values.extend(tail);
        for cumulative in [true, false] {
            app.bench.panes_view.hist_cumulative = cumulative;
            let ctx = egui::Context::default();
            crate::theme::install(&ctx);
            let mut corners = |shown: [bool; 3]| {
                app.bench.panes_view.dist_series = shown;
                let mut at = Vec::new();
                for _ in 0..4 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1280.0, 330.0),
                        )),
                        ..Default::default()
                    };
                    let out = ctx.run(input, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| app.distributions_pane(ui));
                    });
                    at = plates(&out);
                }
                at
            };
            let (top_left, bottom_right) = ((true, true), (false, false));
            assert_eq!(corners([false, true, false]), [top_left], "{cumulative}");
            assert_eq!(
                corners([true, true, false]),
                [bottom_right; 2],
                "{cumulative}"
            );
        }
    }

    /// Three plots stacked keep the last one's axis inside the pane: each
    /// gap's layout spacing is counted (Walter's walk of #1535).
    #[test]
    fn the_last_plots_axis_stays_inside_the_pane() {
        let mut app = super::super::tests::synthetic(300.0, 5.0);
        app.bench.panes_view.dist_series = [true; 3];
        app.update_dist_readings(None);
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        for h in [400.0, 520.0, 700.0] {
            let mut bottom = (0.0, 0.0);
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, h),
                    )),
                    ..Default::default()
                };
                let mut inner = 0.0;
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        inner = ui.max_rect().bottom();
                        app.distributions_pane(ui);
                    });
                });
                let lowest = out
                    .shapes
                    .iter()
                    .filter(|c| matches!(c.shape, egui::Shape::Text(_)))
                    .map(|c| c.shape.visual_bounding_rect().bottom())
                    .fold(0.0, f32::max);
                bottom = (lowest, inner);
            }
            assert!(bottom.0 <= bottom.1 + 0.5, "{h}: {bottom:?}");
        }
    }

    /// A pane too short for every plot names what it leaves out in a grey
    /// chip under the first plot's title, not a line under the plots
    /// (Hugh, #1528).
    #[test]
    fn no_room_is_a_chip_under_the_first_title() {
        let mut app = super::super::tests::synthetic(122.0, 5.0);
        app.bench.panes_view.dist_series = [true; 3];
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut texts = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 200.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.distributions_pane(ui));
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos.y)),
                    _ => None,
                })
                .collect();
        }
        let y = |w: &str| texts.iter().find(|t| t.0 == w).map(|t| t.1);
        let chip = "Amplitude and Beat Error not shown: no room";
        assert!(y(chip).is_some(), "{texts:?}");
        assert!(y("Rate") < y(chip), "{texts:?}");
        assert!(
            !texts.iter().any(|t| t.0.contains("Make the pane taller")),
            "{texts:?}"
        );
    }

    /// A beat error whose sign turns over across a cut: the pane counts
    /// its 2 s values as sizes, as `timegrapher series` does, once core has
    /// read the take, and so draws one hump and not one each side of zero.
    #[test]
    fn a_beat_error_that_turns_over_is_counted_as_sizes() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48000, "syn".into());
        let side = |beat_error_ms| {
            let cfg = SynthConfig {
                duration_s: 60.0,
                beat_error_ms,
                ..Default::default()
            };
            generate(&cfg, |_| 280.0, |_| 0.0).samples
        };
        let audio = [side(0.8), side(-0.8)].concat();
        hear_all(app.bench.recording.live.as_mut().unwrap(), &audio);
        app.refresh_trend();
        app.bench.panes_view.dist_series = [false, false, true];
        app.bench.panes_view.hist_readings = false;
        let values =
            |app: &TimegrapherApp| app.hist_values(SeriesKind::BeatError, true, &theme::DARK).0;
        let signed = values(&app);
        assert!(
            signed.iter().any(|v| *v > 0.5) && signed.iter().any(|v| *v < -0.5),
            "{signed:?}"
        );
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let t = std::time::Instant::now();
        while app.bench.results.dist_readings.is_none() && t.elapsed().as_secs() < 60 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.distributions_pane(ui));
            });
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let sizes = values(&app);
        assert_eq!(sizes, signed.iter().map(|v| v.abs()).collect::<Vec<_>>());
    }

    /// The readings the pane counts are core's (#1144): one per Average
    /// Over, read again when Average Over changes, with the beat error's
    /// source as core chose it over the windows they are made of.
    /// Listening runs on 2 s past the last whole reading: live settles a
    /// 2 s amplitude cell only once a beat's guard of sound follows it,
    /// and a reading needs every cell on the take's one tiling (#636), so
    /// at 120 s the last reading's amplitude is still to come.
    #[test]
    fn readings_are_cores_one_per_average_over() {
        let mut app = super::super::tests::synthetic(122.0, 5.0);
        app.bench.take.average_s = 10.0;
        app.update_dist_readings(None);
        let count = |app: &TimegrapherApp, k| app.hist_values(k, false, &theme::DARK).0;
        let rates = count(&app, SeriesKind::Rate);
        assert!(
            (9..=12).contains(&rates.len()),
            "{} rate readings",
            rates.len()
        );
        assert!(rates.iter().all(|r| (r - 5.0).abs() < 1.0), "{rates:?}");
        let amps = count(&app, SeriesKind::Amplitude);
        assert_eq!(amps.len(), rates.len());
        assert!(amps.iter().all(|a| (a - 280.0).abs() < 10.0), "{amps:?}");
        let (bes, .., selected) = app.hist_values(SeriesKind::BeatError, false, &theme::DARK);
        assert_eq!(bes.len(), rates.len());
        let core = app.bench.results.dist_readings.as_ref().unwrap();
        assert_eq!(
            selected.unwrap().beat_error_source,
            core.got.1.beat_error_source
        );
        app.bench.take.average_s = 20.0;
        app.update_dist_readings(None);
        assert!(
            app.bench.results.dist_readings.is_none(),
            "read on the readings at the old Average Over"
        );
        app.refresh_trend();
        app.update_dist_readings(None);
        let longer = count(&app, SeriesKind::Rate);
        assert!(
            (4..=6).contains(&longer.len()),
            "{} rate readings at 20 s",
            longer.len()
        );
    }

    /// A stretch no reading hears a watch in (the stand's noise, here a
    /// watch's beats the readings say are not one) is left out of the
    /// readings and cut at both ends, as the steadiness tests leave it
    /// out: no reading counts a beat of it (#2480).
    #[test]
    fn the_readings_leave_out_what_no_reading_hears() {
        let mut app = super::super::tests::synthetic(400.0, 5.0);
        app.bench.take.average_s = 10.0;
        for p in &mut app.bench.results.trend {
            if (150.0..=250.0).contains(&p.t) {
                p.heard = false;
            }
        }
        let end = app.bench.recording.live.as_ref().unwrap().duration_s();
        let unheard = timegrapher_core::live::unheard_spans(&app.bench.results.trend, 10.0, end);
        assert_eq!(unheard.len(), 1, "{unheard:?}");
        let (u, v) = unheard[0];
        app.update_dist_readings(None);
        let grids = &app.bench.results.dist_readings.as_ref().unwrap().got.0;
        let rate = &grids[0];
        let mut kept = 0;
        for (i, y) in rate.y.iter().enumerate() {
            let from = rate.t0 + i as f64 * rate.step;
            if y.is_finite() {
                kept += 1;
                assert!(
                    from + rate.step <= u + 1e-6 || from >= v - 1e-6,
                    "a reading over {from}..{} reaches into {u}..{v}",
                    from + rate.step
                );
            }
        }
        assert!(kept >= 20, "{kept} readings");
    }

    /// In positions, a run with a stretch no reading hears a watch in keeps
    /// its time in the Distributions readings, as `series` reads it: the
    /// stretch is left out of the run as a mask is, not joined over, so
    /// the readings after it keep their place (Norm on #2480).
    #[test]
    fn a_runs_unheard_stretch_keeps_the_runs_time_in_the_readings() {
        let mut app = super::super::tests::synthetic(400.0, 5.0);
        app.bench.take.average_s = 10.0;
        app.bench
            .session
            .load(&[(0.0, Position::DialUp), (300.0, Position::DialDown)], &[]);
        app.bench.take.position = Position::DialUp;
        for p in &mut app.bench.results.trend {
            if (100.0..=200.0).contains(&p.t) {
                p.heard = false;
            }
        }
        app.update_dist_readings(None);
        let grids = &app.bench.results.dist_readings.as_ref().unwrap().got.0;
        let rate = &grids[0];
        let last = rate.y.iter().rposition(|y| y.is_finite()).unwrap();
        let end = rate.t0 + (last + 1) as f64 * rate.step;
        assert!(
            (280.0..=300.0 + 1e-6).contains(&end),
            "the Dial Up run's readings end at {end} s, not near its 300 s"
        );
    }

    /// A take opened with a mask reads none of the masked stretch into its
    /// readings over time: its engine is readied with the take's masks, as
    /// `series` reads its heard flags (Norm on #2480).
    #[test]
    fn an_opened_takes_readings_leave_out_its_masks() {
        let app = super::super::tests::synthetic(400.0, 5.0);
        let live = app.bench.recording.live.as_ref().unwrap();
        let log = crate::steady::log_of(live).unwrap();
        let mask = (150.0, 250.0);
        let inputs = super::super::take_io::OpenInputs {
            bph: live.bph(),
            lift_deg: 52.0,
            lift_known: true,
            escapement: Default::default(),
            usb_whine: Default::default(),
            average_s: 10.0,
            masked: vec![mask],
            changes: Vec::new(),
            settles: Vec::new(),
        };
        let trend = super::super::take_io::ready_engine(log, &inputs, &[], None).trend(10.0);
        let read: Vec<_> = trend
            .iter()
            .filter(|p| p.rate_s_per_day.is_some())
            .collect();
        assert!(read.len() >= 200, "{} readings", read.len());
        // To within one 2 s cell, on which the readings are tiled.
        let cell = timegrapher_core::distribution::STRETCH_S;
        for p in read {
            assert!(
                p.t <= mask.0 + cell || p.t - 10.0 >= mask.1 - cell,
                "a reading over {}..{} reaches into the mask {mask:?}",
                p.t - 10.0,
                p.t
            );
        }
    }
}

#[cfg(test)]
mod plot_cache_tests {
    use super::super::tests::hear_all;
    use super::*;

    /// One frame of `reading`'s distribution on an 800 × 400 panel: the
    /// circles it painted.
    fn circles(app: &mut TimegrapherApp, ctx: &egui::Context, reading: SeriesKind) -> usize {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(800.0, 400.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.histogram(ui, reading));
        });
        out.shapes
            .iter()
            .filter(|s| matches!(s.shape, egui::Shape::Circle(_)))
            .count()
    }

    /// A long take's 2 s rates, 40,000 of them, as a 22 h take has: what
    /// the plot draws is thinned to the screen, and a frame with nothing
    /// new works nothing out again (#2171). Each was done afresh every
    /// frame, 40,000 circles and a sort each time.
    #[test]
    fn a_long_takes_plot_is_worked_out_once_and_drawn_at_screen_size() {
        let mut app = super::super::tests::synthetic(30.0, 12.0);
        app.bench.panes_view.hist_readings = false;
        let ctx = super::super::tests::themed();
        let _ = circles(&mut app, &ctx, SeriesKind::Rate);
        let first = app.bench.panes_view.dist.rate_2s.values.len();
        assert!(first > 5, "{first}");
        // 40,000 more 2 s rates spread like a real watch's.
        let more = (0..40_000).map(|i| {
            let i = f64::from(i);
            (
                30.0 + 2.0 * i,
                12.0 + 8.0 * (i * 0.7).sin() + 3.0 * (i * 0.13).cos(),
            )
        });
        app.bench.panes_view.dist.rate_2s.values.extend(more);
        let drawn = circles(&mut app, &ctx, SeriesKind::Rate);
        let plot = app.bench.panes_view.dist.plots[SeriesKind::Rate as usize]
            .clone()
            .unwrap();
        assert_eq!(plot.n, first + 40_000);
        assert!(plot.pts.len() > 39_000, "{}", plot.pts.len());
        // The plot is about 740 × 350 pt: a curve across it needs no
        // more than a point every half a point along its length, even
        // on the frame the values change.
        assert!((100..4_400).contains(&drawn), "{drawn} circles");
        // Nothing new: the same plot, not worked out again.
        let _ = circles(&mut app, &ctx, SeriesKind::Rate);
        let again = app.bench.panes_view.dist.plots[SeriesKind::Rate as usize]
            .clone()
            .unwrap();
        assert!(std::sync::Arc::ptr_eq(&plot, &again));
        // A new stretch, the other view, another Average Over, another
        // position, or a new mask: worked out again.
        app.bench
            .panes_view
            .dist
            .rate_2s
            .values
            .push((80_100.0, 12.0));
        let changes: [fn(&mut TimegrapherApp); 5] = [
            |_| {},
            |a| a.bench.panes_view.hist_cumulative = true,
            |a| a.bench.take.average_s = 20.0,
            |a| a.bench.take.position = Position::DialDown,
            |a| a.bench.take.rev.masks += 1,
        ];
        let mut was = again;
        for change in changes {
            change(&mut app);
            let _ = circles(&mut app, &ctx, SeriesKind::Rate);
            let now = app.bench.panes_view.dist.plots[SeriesKind::Rate as usize]
                .clone()
                .unwrap();
            assert!(!std::sync::Arc::ptr_eq(&was, &now));
            was = now;
        }
        assert_eq!(was.n, first + 40_001);
    }

    /// The 2 s plot is worked out again when only the readings' heard
    /// flags change, and then holds none of the stretch no reading hears a
    /// watch in (#2480).
    #[test]
    fn the_2_s_plot_follows_the_heard_flags() {
        let mut app = super::super::tests::synthetic(400.0, 5.0);
        app.bench.take.average_s = 10.0;
        app.bench.panes_view.hist_readings = false;
        let ctx = super::super::tests::themed();
        let amp = SeriesKind::Amplitude as usize;
        let _ = circles(&mut app, &ctx, SeriesKind::Amplitude);
        let was = app.bench.panes_view.dist.plots[amp].clone().unwrap();
        for p in &mut app.bench.results.trend {
            if (150.0..=250.0).contains(&p.t) {
                p.heard = false;
            }
        }
        let _ = circles(&mut app, &ctx, SeriesKind::Amplitude);
        let now = app.bench.panes_view.dist.plots[amp].clone().unwrap();
        assert!(!std::sync::Arc::ptr_eq(&was, &now));
        assert_eq!(now.n, app.position_windows().len());
        assert!(now.n + 40 <= was.n, "{} then {}", was.n, now.n);
    }

    /// The 2 s values, the amplitude and beat error windows and the 2 s
    /// rates, leave out every one reaching into a stretch no reading hears
    /// a watch in, as `series` reads them (Norm on #2480).
    #[test]
    fn the_2_s_values_leave_out_what_no_reading_hears() {
        let mut app = super::super::tests::synthetic(400.0, 5.0);
        app.bench.take.average_s = 10.0;
        app.bench.panes_view.hist_readings = false;
        for p in &mut app.bench.results.trend {
            if (150.0..=250.0).contains(&p.t) {
                p.heard = false;
            }
        }
        let end = app.bench.recording.live.as_ref().unwrap().duration_s();
        let unheard = timegrapher_core::live::unheard_spans(&app.bench.results.trend, 10.0, end);
        assert_eq!(unheard.len(), 1, "{unheard:?}");
        let (u, v) = unheard[0];
        let outside = |a: f64, b: f64| b <= u + 1e-9 || a >= v - 1e-9;
        let windows = app.position_windows();
        assert!(windows.len() >= 100, "{} windows", windows.len());
        for w in &windows {
            assert!(
                outside(w.start_s, w.end_s),
                "a 2 s window over {}..{} reaches into {u}..{v}",
                w.start_s,
                w.end_s
            );
        }
        let ctx = super::super::tests::themed();
        let _ = circles(&mut app, &ctx, SeriesKind::Rate);
        let rates = &app.bench.panes_view.dist.rate_2s.values;
        assert!(rates.len() >= 100, "{} 2 s rates", rates.len());
        for &(from, _) in rates {
            let to = from + RateTwoS::STEP_S;
            assert!(
                outside(from, to),
                "a 2 s rate over {from}..{to} reaches into {u}..{v}"
            );
        }
    }

    /// A 400 s take of a watch at an Average Over of 10 s, of which only
    /// the readings about 200 s are said to hear it.
    fn heard_once() -> TimegrapherApp {
        let mut app = super::super::tests::synthetic(400.0, 5.0);
        app.bench.take.average_s = 10.0;
        for p in &mut app.bench.results.trend {
            p.heard = (199.0..=201.0).contains(&p.t);
        }
        app
    }

    /// What the whole take was last read as, as if asked now, but for
    /// `unheard` fewer readings that hear no watch.
    fn read_as(app: &mut TimegrapherApp, watch: bool, unheard: usize) {
        let results = &mut app.bench.results;
        let heard = results.trend.iter().filter(|p| p.heard).count();
        let asked = super::results::WholeAsked {
            opens: app.bench.take.rev.opens,
            run: results.trend_run,
            heard,
            unheard: results.trend.len() - heard - unheard,
        };
        *results.watch_in_whole.borrow_mut() = Some((asked, watch));
    }

    /// Seconds a watch counts as heard, settled here.
    fn heard_now(app: &mut TimegrapherApp) -> f64 {
        app.settle_chance(None);
        app.heard_in_position()
    }

    /// One reading that hears a watch counts where the take as a whole
    /// reads as one: too few readings end to end are chance only in a take
    /// that reads as no watch (#4294).
    #[test]
    fn one_reading_heard_counts_in_a_take_that_reads_as_a_watch() {
        let mut app = heard_once();
        assert!(heard_now(&mut app) > 0.0);
        app.refresh_rate_2s();
        let rates = &app.bench.panes_view.dist.rate_2s.values;
        assert!((1..=10).contains(&rates.len()), "{rates:?}");
        assert!(!app.position_windows().is_empty());
    }

    /// A take that read as no watch is kept as one while more of none is
    /// heard, so a long empty stand isn't read whole at each reading, and
    /// is read again once another reading hears a watch, or the readings
    /// are read again, though no more of them (#4294).
    #[test]
    fn no_watch_is_asked_again_only_when_one_is_heard_or_all_is_read_again() {
        let mut app = heard_once();
        read_as(&mut app, false, 0);
        assert_eq!(heard_now(&mut app), 0.0);
        let last = *app.bench.results.trend.last().unwrap();
        let hears = |app: &mut TimegrapherApp, heard: bool| {
            app.bench.results.trend.push(TrendPoint { heard, ..last });
            heard_now(app)
        };
        assert_eq!(hears(&mut app, false), 0.0);
        assert!(hears(&mut app, true) > 0.0);
        read_as(&mut app, false, 0);
        assert_eq!(heard_now(&mut app), 0.0);
        let again = app.bench.results.trend.clone();
        app.put_trend(again);
        assert!(heard_now(&mut app) > 0.0);
    }

    /// A take that read as a watch is read again once another reading hears
    /// none, as when the watch is lifted off after 20 s (#4294).
    #[test]
    fn a_watch_is_asked_again_when_none_is_heard() {
        let mut app = heard_once();
        let asked = |app: &TimegrapherApp| {
            let kept = app.bench.results.watch_in_whole.borrow();
            kept.as_ref().unwrap().0.unheard
        };
        read_as(&mut app, true, 1);
        let was = asked(&app);
        assert!(heard_now(&mut app) > 0.0);
        assert_eq!(asked(&app), was + 1, "asked again");
    }

    /// The readings counted are let go once what is heard turns to chance:
    /// the time heard drops to none, which alone reads nothing again
    /// (Vernon on #4319).
    #[test]
    fn the_readings_go_once_what_is_heard_is_chance() {
        let mut app = super::super::tests::synthetic(400.0, 5.0);
        app.bench.take.average_s = 10.0;
        for p in &mut app.bench.results.trend {
            p.heard = p.t % 80.0 < 10.0;
        }
        let readings = |app: &mut TimegrapherApp| {
            app.update_dist_readings(None);
            app.hist_values(SeriesKind::Rate, false, &theme::DARK)
                .0
                .len()
        };
        assert!(readings(&mut app) > 0);
        read_as(&mut app, false, 0);
        assert_eq!(readings(&mut app), 0);
    }

    /// The window reads the whole take in the background: until it has a
    /// take's first answer nothing counts as heard, also where nothing was
    /// heard before, and while one is read again the last stands (Vernon on
    /// #4319).
    #[test]
    fn the_window_waits_for_no_whole_reading() {
        let mut app = heard_once();
        let ctx = super::super::tests::themed();
        let once = app.bench.results.trend.clone();
        for p in &mut app.bench.results.trend {
            p.heard = false;
        }
        app.settle_chance(Some(&ctx));
        app.bench.results.trend = once;
        app.settle_chance(Some(&ctx));
        assert_eq!(app.heard_in_position(), 0.0);
        let started = std::time::Instant::now();
        while app.heard_in_position() == 0.0 {
            assert!(started.elapsed().as_secs() < 60, "never read");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.settle_chance(Some(&ctx));
        }
        let again = app.bench.results.trend.clone();
        app.put_trend(again);
        app.settle_chance(Some(&ctx));
        assert!(app.bench.results.watch_job.borrow().is_some(), "read again");
        assert!(app.heard_in_position() > 0.0, "the last answer stands");
        app.bench.take.rev.new_take();
        app.put_trend(app.bench.results.trend.clone());
        app.settle_chance(Some(&ctx));
        assert_eq!(app.heard_in_position(), 0.0, "but not for another take");
    }

    /// A watch heard for long keeps its figures where few readings then
    /// count, as after a move, while the whole take is read for the first
    /// time (Vernon on #4319).
    #[test]
    fn a_watch_heard_for_long_waits_for_no_answer() {
        let ctx = super::super::tests::themed();
        let once = heard_once().bench.results.trend;
        let mut app = super::super::tests::synthetic(400.0, 5.0);
        app.settle_chance(Some(&ctx));
        app.bench.results.trend = once;
        app.settle_chance(Some(&ctx));
        assert!(app.bench.results.watch_job.borrow().is_some(), "not asked");
        assert!(app.heard_in_position() > 0.0);
    }

    /// 60 s listened to of beats scattered as noise's are, all of whose
    /// readings are said to hear a watch, and `watch_s` more to listen to, of
    /// a watch at +5 s/d.
    fn noise_heard(watch_s: f64) -> (TimegrapherApp, Vec<f32>) {
        use timegrapher_core::synth::{generate, SynthConfig};
        let cfg = SynthConfig {
            duration_s: 60.0 + watch_s,
            rate_s_per_day: 5.0,
            ..Default::default()
        };
        let scatter = |t: f64| {
            if t < 60.0 {
                8000.0 * (40.0 * t).sin()
            } else {
                0.0
            }
        };
        let mut noise = generate(&cfg, |_| 280.0, scatter).samples;
        let watch = noise.split_off(60 * 48_000);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.take.bph = Some(28_800);
        app.set_average(10.0);
        app.reset_session(48_000, "syn".into());
        let live = app.bench.recording.live.as_mut().unwrap();
        super::super::tests::hear_all(live, &noise);
        app.refresh_trend();
        for p in &mut app.bench.results.trend {
            p.heard = true;
        }
        (app, watch)
    }

    /// `more` listened to, its readings added to the run as listening adds
    /// them.
    fn listen_on(app: &mut TimegrapherApp, more: &[f32]) {
        let live = app.bench.recording.live.as_mut().unwrap();
        let from = live.duration_s();
        super::super::tests::hear_all(live, more);
        let new = live.trend_from(from + 0.5, 10.0);
        app.bench.results.trend.extend(new);
    }

    /// Noise that passes for a watch before the watch is put on counts no
    /// longer once the watch is known, though it was asked about before,
    /// and what was read of it is let go (#4623).
    #[test]
    fn noise_before_the_watch_goes_once_the_watch_is_heard() {
        let (mut app, watch) = noise_heard(90.0);
        app.update_dist_readings(None);
        assert!(heard_now(&mut app) > 50.0, "no watch yet to tell it by");
        assert!(app.bench.results.leads.is_some(), "asked");
        assert!(app.bench.results.dist_readings.is_some());
        listen_on(&mut app, &watch);
        app.settle_chance(None);
        assert!(app.bench.results.dist_readings.is_none(), "let go");
        app.update_dist_readings(None);
        let runs = app.heard_runs().read;
        assert_eq!(runs.len(), 1, "{runs:?}");
        assert!((55.0..=72.0).contains(&runs[0].0), "{runs:?}");
        let rates = app.hist_values(SeriesKind::Rate, false, &theme::DARK).0;
        assert!((4..=9).contains(&rates.len()), "{rates:?}");
        assert!(rates.iter().all(|r| (r - 5.0).abs() < 5.0), "{rates:?}");
    }

    /// The window reads where the watch starts in the background: until it
    /// has a take's first answer nothing counts where the take is first
    /// heard after its start, and the last stands while it is read again
    /// (#4623).
    #[test]
    fn the_window_shows_no_noise_before_the_watch_meanwhile() {
        let ctx = super::super::tests::themed();
        let (mut app, watch) = noise_heard(200.0);
        listen_on(&mut app, &watch);
        for p in &mut app.bench.results.trend {
            p.heard &= p.t > 30.0;
        }
        let started = std::time::Instant::now();
        app.settle_chance(Some(&ctx));
        assert!(app.bench.results.lead_job.is_some(), "not asked");
        assert_eq!(app.heard_in_position(), 0.0);
        while app.heard_in_position() == 0.0 {
            assert!(started.elapsed().as_secs() < 60, "never read");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.settle_chance(Some(&ctx));
        }
        let from = app.heard_runs().read[0].0;
        assert!((55.0..=72.0).contains(&from), "{from}");
        let again = app.bench.results.trend.clone();
        app.put_trend(again);
        app.settle_chance(Some(&ctx));
        assert!(app.bench.results.lead_job.is_some(), "read again");
        assert_eq!(app.heard_runs().read[0].0, from, "the last answer stands");
        app.bench.take.rev.new_take();
        app.put_trend(app.bench.results.trend.clone());
        app.settle_chance(Some(&ctx));
        assert_eq!(app.heard_in_position(), 0.0, "but not for another take");
        for p in &mut app.bench.results.trend {
            p.heard = true;
        }
        app.bench.take.rev.new_take();
        app.settle_chance(Some(&ctx));
        let from = app.heard_runs().read[0].0;
        assert_eq!(from, 0.0, "nor for one heard from its start");
    }

    /// A watch heard from the start keeps its first seconds beside a mask:
    /// the masked ones are left out where the watch's start is read, not
    /// taken for ones it is missing in (#4623).
    #[test]
    fn a_mask_near_the_start_leaves_the_seconds_before_it() {
        let mut app = super::super::tests::synthetic(300.0, 5.0);
        app.set_masked(vec![(14.0, 60.0)]);
        app.refresh_trend();
        app.settle_chance(None);
        assert!(app.bench.results.leads.is_some(), "asked");
        let runs = app.heard_runs().read;
        assert_eq!(runs[0].0, 0.0, "{runs:?}");
        assert!(heard_now(&mut app) > 230.0, "{runs:?}");
    }

    /// Where noise that passes for a watch runs on into the watch, the
    /// stretch heard never starts anew: it is read again once twice as
    /// long, and not before (#4623).
    #[test]
    fn noise_that_runs_on_into_the_watch_is_read_again_at_twice_its_length() {
        let ctx = super::super::tests::themed();
        let (mut app, watch) = noise_heard(90.0);
        app.settle_chance(None);
        let asked = app.bench.results.leads.as_ref().unwrap().0.stretch;
        let (start, end) = asked.unwrap();
        assert!(start == 0.0 && end > 50.0, "{asked:?}");
        let (first, rest) = watch.split_at(30 * 48_000);
        for (more, again) in [(first, false), (rest, true)] {
            listen_on(&mut app, more);
            for p in &mut app.bench.results.trend {
                p.heard = true;
            }
            app.settle_chance(Some(&ctx));
            assert_eq!(app.bench.results.lead_job.is_some(), again);
            assert_eq!(app.heard_runs().read[0].0, 0.0);
        }
        app.settle_chance(None);
        while app.bench.results.lead_job.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.settle_chance(None);
        }
        let from = app.heard_runs().read[0].0;
        // The first reading to end in the watch reaches 10 s back.
        assert!((50.0..=62.0).contains(&from), "{from}");
        app.settle_chance(Some(&ctx));
        assert!(app.bench.results.lead_job.is_none(), "the answer stands");
    }

    /// The readings kept without the noise follow the run's as listening
    /// adds one, and puts one in the place of the last, and the noise as it
    /// is read anew (#4623).
    #[test]
    fn the_readings_without_the_noise_follow_the_run_and_the_noise() {
        let (mut app, watch) = noise_heard(90.0);
        listen_on(&mut app, &watch);
        app.settle_chance(None);
        let (mut asked, leads) = app.bench.results.leads.clone().unwrap();
        assert_eq!(leads.len(), 1, "{leads:?}");
        let follow = |app: &mut TimegrapherApp| {
            let mut want = app.bench.results.trend.clone();
            timegrapher_core::heard_read::unhear(&mut want, &leads);
            app.settle_chance(None);
            app.bench.results.unled.as_ref().unwrap().1 == want
        };
        let last = *app.bench.results.trend.last().unwrap();
        let added = [
            (0, 0.5, false),
            (2, -0.2, true),
            (3, -1.2, true),
            (1, 0.0, true),
        ];
        for (gone, later, heard) in added {
            let trend = &mut app.bench.results.trend;
            trend.truncate(trend.len() - gone);
            let t = last.t + later;
            trend.push(TrendPoint { t, heard, ..last });
            assert!(follow(&mut app), "{gone} gone, one added at {t}");
        }
        asked.starts.clear();
        app.bench.results.leads = Some((asked, vec![(0.0, 20.0)]));
        app.bench.results.unled = None;
        assert!(follow(&mut app), "the noise read anew");
    }

    /// The Amplitude plot is worked out again when listening brings a
    /// new 2 s window, and for a break listening adds, a move or a
    /// settling, none of which moves the take's [`Revision`] (#2171).
    #[test]
    fn the_amplitude_plot_follows_new_windows_breaks_moves_and_settling() {
        use timegrapher_core::synth::{generate, SynthConfig};
        // One watch heard for 40 s, the last 10 s held back.
        let audio = generate(
            &SynthConfig {
                duration_s: 40.0,
                rate_s_per_day: 12.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let (first, rest) = audio.samples.split_at(48_000 * 30);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48_000, "syn".into());
        let push = |app: &mut TimegrapherApp, s: &[f32]| {
            hear_all(app.bench.recording.live.as_mut().unwrap(), s);
        };
        push(&mut app, first);
        app.bench.panes_view.hist_readings = false;
        let ctx = super::super::tests::themed();
        let amp = SeriesKind::Amplitude as usize;
        let plot = |app: &mut TimegrapherApp| {
            let _ = circles(app, &ctx, SeriesKind::Amplitude);
            app.bench.panes_view.dist.plots[amp].clone().unwrap()
        };
        let mut was = plot(&mut app);
        assert!(was.n > 5, "{}", was.n);
        let rev = app.bench.take.rev;
        // The last 10 s heard: new windows and no break, worked out again.
        push(&mut app, rest);
        assert!(app
            .bench
            .recording
            .live
            .as_ref()
            .unwrap()
            .breaks()
            .is_empty());
        let changes: [fn(&mut TimegrapherApp); 4] = [
            |_| {},
            |a| {
                a.bench
                    .recording
                    .live
                    .as_mut()
                    .unwrap()
                    .set_breaks(vec![15.0])
            },
            |a| {
                let stretches = [(0.0, Position::DialUp), (20.0, Position::DialDown)];
                a.bench.session.load(&stretches, &[]);
            },
            |a| {
                let stretches = [(0.0, Position::DialUp), (20.0, Position::DialDown)];
                a.bench.session.load(&stretches, &[(20.0, 25.0)]);
            },
        ];
        for change in changes {
            change(&mut app);
            let now = plot(&mut app);
            assert!(!std::sync::Arc::ptr_eq(&was, &now));
            was = now;
        }
        assert_eq!(
            app.bench.take.rev, rev,
            "each change above moved no revision"
        );
    }

    /// With Values on Readings, the plot is worked out again when core's
    /// readings come in from the background (#2171).
    #[test]
    fn the_readings_plot_follows_cores_readings_as_they_come() {
        let mut app = super::super::tests::synthetic(122.0, 5.0);
        app.bench.take.average_s = 10.0;
        app.bench.panes_view.hist_readings = true;
        let ctx = super::super::tests::themed();
        let rate = SeriesKind::Rate as usize;
        let _ = circles(&mut app, &ctx, SeriesKind::Rate);
        let before = app.bench.panes_view.dist.plots[rate].clone().unwrap();
        assert_eq!(before.n, 0, "no readings read yet");
        app.update_dist_readings(None);
        let _ = circles(&mut app, &ctx, SeriesKind::Rate);
        let after = app.bench.panes_view.dist.plots[rate].clone().unwrap();
        assert!(after.n >= 9, "{} readings", after.n);
    }

    /// Thinning keeps both ends and leaves every value's point within
    /// half a point of one drawn, so what shows is the same.
    #[test]
    fn thinning_leaves_every_point_within_half_a_point_of_one_drawn() {
        let t = egui_plot::PlotTransform::new(
            egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(600.0, 300.0)),
            egui_plot::PlotBounds::from_min_max([0.0, -3.5], [100.0, 3.5]),
            egui::Vec2b::new(false, false),
        );
        let pts: Vec<[f64; 2]> = (0..20_000)
            .map(|i| {
                let q = (f64::from(i) + 0.5) / 20_000.0;
                let z = timegrapher_core::histogram::normal_quantile(q);
                [50.0 + 12.0 * z, z]
            })
            .collect();
        let kept = on_screen(&pts, &t, ([0.0, 100.0], [-3.5, 3.5]));
        assert_eq!(kept.first(), pts.first());
        assert_eq!(kept.last(), pts.last());
        assert!(kept.len() < 3_000, "{}", kept.len());
        let at = |p: &[f64; 2]| t.position_from_point(&egui_plot::PlotPoint::new(p[0], p[1]));
        for p in &pts {
            let near = kept
                .iter()
                .map(|k| (at(k) - at(p)).length())
                .fold(f32::INFINITY, f32::min);
            assert!(near < 0.5, "{p:?} is {near} pt from a drawn point");
        }
        // A last value within half a point of the one drawn before it is
        // still drawn: the curve reaches its end.
        let close = [[50.0, 0.0], [50.01, 0.001], [50.02, 0.002]];
        let kept = on_screen(&close, &t, ([0.0, 100.0], [-3.5, 3.5]));
        assert_eq!(kept, vec![close[0], close[2]]);
    }
}

#[cfg(test)]
mod wait_tests {
    use super::super::tests::{self, hear_all, painted_text, screen, synthetic, themed};
    use super::*;

    /// The Distributions pane, with too few readings, says the cards' wait
    /// in their words while they withhold; "yet" only while listening, as a
    /// stopped take promises no more readings (#2123).
    #[test]
    fn distributions_say_the_cards_wait_and_yet_only_while_listening() {
        // Stopped on silence: the cards' fact, drawn in each plot's place.
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48000, "quiet".into());
        let live = app.bench.recording.live.as_mut().unwrap();
        hear_all(live, &vec![0.0_f32; 48_000 * 15]);
        app.update_dist_readings(None);
        let (title, _) = app.cards_unheard().expect("the cards wait");
        assert_eq!(title, "No Beats Heard");
        assert_eq!(app.too_few_words(false), title);
        let ctx = themed();
        let mut drawn = String::new();
        for _ in 0..3 {
            let out = ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.distributions_pane(ui));
            });
            drawn = painted_text(&out);
        }
        assert!(drawn.contains("No Beats Heard"), "{drawn}");
        assert!(!drawn.contains("yet"), "{drawn}");
        // A watch heard, the cards with figures, stopped, its readings
        // read and current: too few, no "yet".
        let mut app = synthetic(12.0, 0.0);
        app.update_dist_readings(None);
        assert_eq!(app.cards_unheard(), None);
        assert!(app.dist_readings_current());
        assert_eq!(app.too_few_words(false), "Not enough readings");
        // Listening: more are to come.
        let base = std::env::temp_dir().join(format!("tg-dist-yet-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&base);
        let _tx = tests::queued_capture(&mut app, &base);
        assert!(app.running());
        assert_eq!(app.too_few_words(false), "Not enough readings yet");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Stopped, figures on the cards, while the readings are read again
    /// after Average Over changes: more are to come, so never the final
    /// "Not enough readings"; once read, the plots (Trevor 189 on #2782).
    #[test]
    fn distributions_say_yet_while_their_readings_are_read_again() {
        let mut app = synthetic(122.0, 5.0);
        app.update_dist_readings(None);
        assert!(app.dist_readings_current());
        let draw = |app: &mut TimegrapherApp| {
            let ctx = themed();
            let mut drawn = String::new();
            for _ in 0..3 {
                let out = ctx.run(screen(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.distributions_pane(ui));
                });
                drawn = painted_text(&out);
            }
            drawn
        };
        app.bench.take.average_s = 20.0;
        assert!(!app.trend_current() && !app.running());
        assert_eq!(app.cards_unheard(), None, "figures on the cards");
        assert_eq!(app.too_few_words(false), "Not enough readings yet");
        let drawn = draw(&mut app);
        assert!(drawn.contains("Not enough readings yet"), "{drawn}");
        let finals = drawn.matches("Not enough readings").count();
        assert_eq!(drawn.matches("Not enough readings yet").count(), finals);
        // Read again: the plots, no words in their place.
        app.refresh_trend();
        app.update_dist_readings(None);
        assert!(app.dist_readings_current());
        assert!(!draw(&mut app).contains("Not enough readings"));
    }

    /// Each part of the readings being current, alone: a job reading them
    /// again, or readings kept for another Average Over, means more may
    /// come; the 2 s values, worked out here and now, never wait on them,
    /// so a stopped take with too few 2 s stretches says the final form
    /// (Trevor 189 on #2782).
    #[test]
    fn distributions_wait_on_each_part_of_their_readings_and_only_for_them() {
        let mut app = synthetic(122.0, 5.0);
        app.update_dist_readings(None);
        assert!(app.dist_readings_current());
        // A job pending over readings at the current key.
        let (_tx, rx) = std::sync::mpsc::channel();
        let key = app.dist_key();
        app.bench.results.dist_job = Some(DistRead {
            key,
            upto_s: 0.0,
            got: rx,
        });
        assert_eq!(app.too_few_words(false), "Not enough readings yet");
        app.bench.results.dist_job = None;
        // Readings at an old Average Over, the trend read again.
        app.bench.take.average_s = 20.0;
        app.refresh_trend();
        assert!(app.trend_current() && app.bench.results.dist_job.is_none());
        assert_eq!(app.too_few_words(false), "Not enough readings yet");
        // The 2 s values don't wait on the readings.
        assert_eq!(app.too_few_words(true), "Not enough readings");
        // Drawn: 2 s view, stopped, too few stretches outside a mask.
        let mut app = synthetic(20.0, 5.0);
        app.bench.panes_view.hist_readings = false;
        app.bench.take.masked = vec![(0.0, 15.0)];
        assert_eq!(app.cards_unheard(), None, "figures on the cards");
        let ctx = themed();
        let mut drawn = String::new();
        for _ in 0..3 {
            let out = ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.distributions_pane(ui));
            });
            drawn = painted_text(&out);
        }
        assert!(drawn.contains("Not enough readings"), "{drawn}");
        assert!(!drawn.contains("yet"), "{drawn}");
    }

    /// A Profile side with no facts says "yet" only while listening at the
    /// newest beats; stopped, or at a past moment on the strip, that there
    /// are too few, as no more will come there (Hugh 99 on #2782). Drawn
    /// whole in the facts box.
    #[test]
    fn the_profile_says_yet_only_while_more_beats_will_come() {
        let mut app = synthetic(30.0, 0.0);
        assert_eq!(app.cards_unheard(), None, "figures on the cards");
        assert_eq!(app.no_facts_words(None), "Not enough beats");
        let ctx = themed();
        let mut drawn = String::new();
        for _ in 0..2 {
            let out = ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let none = app.no_facts_words(None);
                    let opt = crate::profiles::Options::default();
                    crate::profiles::draw(ui, &[None, None], opt, None, None, ("band", &none));
                });
            });
            drawn = painted_text(&out);
        }
        assert!(drawn.contains("Not enough beats"), "{drawn}");
        assert!(!drawn.contains("yet"), "{drawn}");
        // The cards' wait, while they withhold, comes first.
        assert_eq!(app.no_facts_words(Some("Analysing".into())), "Analysing");
        // Listening at the newest beats: more are to come.
        let base = std::env::temp_dir().join(format!("tg-profile-yet-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&base);
        let _tx = tests::queued_capture(&mut app, &base);
        assert_eq!(app.no_facts_words(None), "Not enough beats yet");
        // A past moment on the strip while listening: none will come there.
        app.bench.panes_view.strip_end = Some(10.0);
        assert_eq!(app.no_facts_words(None), "Not enough beats");
        let _ = std::fs::remove_dir_all(&base);
    }
}
