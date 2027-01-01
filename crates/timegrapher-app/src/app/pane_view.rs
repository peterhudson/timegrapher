//! How the panes look: the Paper Strip's view, follow and fit, its
//! overlays and rate line, the charts drawn and their fit and follow, the
//! shared time cursor, and the test, Steadiness, Scope and Distributions
//! panes' series and Info switches (#1988). One per bench, kept in the
//! settings with the bench's station; a bench new to its station starts
//! from a copy of the bench on show's (#1862, M7).

use super::*;

/// The strip and chart switches and views.
pub(super) struct PaneView {
    /// A take started or opened: the time panes' gutter fits its labels
    /// afresh (Hugh on #1239).
    pub(super) gutter_fresh: bool,
    pub(super) strip: StripView,
    /// Keep the newest beats on the centre line, sliding the rest.
    pub(super) follow: bool,
    /// Draw the rate reading as a line over the strip.
    pub(super) rate_line: bool,
    /// Faint parallels to the rate line across the strip.
    pub(super) rate_guides: bool,
    /// Amplitude, rate and beat error drawn over the strip.
    pub(super) overlays: [bool; 3],
    /// The temperature logged, drawn over it too (#739).
    pub(super) strip_temperature: bool,
    /// The readings the Charts pane draws: rate, amplitude, beat error.
    pub(super) chart_series: [bool; 3],
    /// The charts drawn last frame: those turned on that had room. The
    /// key names only these.
    pub(super) charts_drawn: [bool; 3],
    /// The time under the pointer on the strip or a chart, drawn as a
    /// cursor on all of them: last frame's, and this frame's so far.
    pub(super) cursor_t: Option<f64>,
    pub(super) cursor_next: Option<f64>,
    /// Asked to put the charts back on the whole session, following new
    /// beats: set by the button, applied by every chart on the next frame.
    pub(super) charts_to_live: bool,
    pub(super) charts_to_live_now: bool,
    /// Whether the charts show the whole session, as the pane's Fit
    /// switch shows (#1063).
    pub(super) charts_fit: bool,
    /// The time under the pointer over any chart last frame, which every
    /// chart's lane reads its values at (#1063).
    pub(super) charts_over: Option<f64>,
    /// The charts, panned or zoomed, end at the newest reading and follow
    /// new ones at the length they show (Hugh, #1070).
    pub(super) charts_follow: bool,
    /// The averaging time each chart last drew with: a new one rescales
    /// its values, which spread wider or narrower with it.
    pub(super) chart_average_drawn: std::collections::HashMap<&'static str, f64>,
    /// `None` follows the newest beat; otherwise the time at the newest
    /// edge of the strip. The strip, the chart marker for it and the sound
    /// panes (the Tick Tock Profile and the Scope) follow this; the
    /// readings show the newest.
    pub(super) strip_end: Option<f64>,
    /// The strip's view and Rate Line and Parallel Guides before an opened
    /// take was fitted, and the fitted view: Listen brings them back.
    pub(super) live_strip: Option<LiveStrip>,
    /// Fit, on the Paper Strip: while on, the strip's length is the whole
    /// session so far, growing as beats arrive. Any zoom or pan of the
    /// strip's time turns it off.
    pub(super) strip_fit: bool,
    /// The unrounded length a run of strip zooms is heading for.
    pub(super) strip_zoom_s: Option<f64>,
    /// Whether Fit was on before an opened take was fitted.
    pub(super) live_fit: bool,
    /// The Dynamic Poise pane's Plot, Dial and Balance on or off, and its
    /// Info.
    pub(super) poise_views: crate::settings::PoiseViews,
    pub(super) poise_info: bool,
    /// Whether the Complication pane's Info panel shows.
    pub(super) complication_info: bool,
    /// The readings the Distributions pane draws.
    pub(super) dist_series: [bool; 3],
    /// Whether the Power Reserve charts leave outlying hours off their
    /// scale (#4520).
    pub(super) reserve_hide_outliers: bool,
    /// The charts the Power Reserve, Positions and Complication panes draw (#1729).
    pub(super) reserve_series: [bool; 3],
    /// The Power Reserve pane's chart of the temperature (#739).
    pub(super) reserve_temperature: bool,
    pub(super) positions_series: [bool; 3],
    pub(super) complication_series: [bool; 3],
    /// Show the cumulative share instead of the probability plot.
    pub(super) hist_cumulative: bool,
    /// The Power Reserve and Positions Test panes' Info panels open (#1528).
    pub(super) reserve_info: bool,
    pub(super) positions_info: bool,
    /// The histograms count the readings rather than each 2 seconds of beats.
    pub(super) hist_readings: bool,
    pub(super) iso_view: isochronism::View,
    /// The rate over each 2 seconds of beats, for the rate's distribution.
    pub(super) dist: distributions::DistState,
    /// The series each Steadiness pane shows: rate, amplitude, beat error.
    pub(super) steady_series: std::collections::BTreeMap<steady::View, [bool; 3]>,
    /// The Periods pane's scores in dB.
    pub(super) periods_db: bool,
    /// The FFT pane's rate as the beat timing's spectrum, in ms.
    pub(super) fft_timing: bool,
    /// Each STFT and Wavelet Map pane's colours in dB.
    pub(super) maps_db: steady::PerPane,
    /// The calibre's wheels and meshes marked on each pane's period axes.
    pub(super) show_marks: steady::MarkSwitches,
    /// Each Steadiness pane's Info panel open.
    pub(super) steady_info: steady::PerPane,
    pub(super) scope_view: scope::View,
    /// The rate, amplitude and beat error figures above the panes.
    pub(super) show_readings: bool,
    /// Those cards pinned open in the layout, else a strip that opens them.
    pub(super) readings_pinned: bool,
    /// Where the Positions Test and Power Reserve panes were last drawn,
    /// for the question to sit clear of the results it asks about.
    pub(super) results_rects: [Option<egui::Rect>; 2],
    /// The height each pane with plots needed last frame for its toolbar
    /// and one plot at a readable size, kept clear by [`keep_room`].
    pub(super) pane_need: std::collections::HashMap<Pane, f32>,
    /// Rows and columns of panes whose divider the user dragged: their
    /// sizes stand, a pane's least apart, until a pane in them is shown
    /// or hidden.
    pub(super) panes_dragged: std::collections::HashSet<TileId>,
    /// Panes drawn too short for their plot, last frame.
    pub(super) panes_short: std::collections::HashSet<Pane>,
    /// The top of the pane being drawn, for working out its need.
    pub(super) pane_top: f32,
    pub(super) panes: Tree<Pane>,
    /// The panes tucked away on the window's edges, hidden in `panes`.
    pub(super) tucks: tucked::Tucks,
    /// A pane being saved as a picture, and the folder the last one went to.
    pub(super) export: Option<PaneExport>,
    pub(super) export_dir: Option<PathBuf>,
    /// How the tick and tock sound is drawn.
    pub(super) sound_opts: profiles::Options,
}

impl Default for PaneView {
    fn default() -> Self {
        Self {
            gutter_fresh: false,
            strip: PaneSettings::default().strip,
            follow: false,
            rate_line: true,
            rate_guides: true,
            overlays: [true, false, false],
            strip_temperature: true,
            chart_series: RATE_ONLY,
            charts_drawn: [true; 3],
            cursor_t: None,
            cursor_next: None,
            charts_to_live: false,
            charts_to_live_now: false,
            charts_fit: true,
            charts_over: None,
            charts_follow: false,
            chart_average_drawn: Default::default(),
            strip_end: None,
            live_strip: None,
            strip_fit: false,
            strip_zoom_s: None,
            live_fit: false,
            poise_views: crate::settings::PoiseViews::default(),
            poise_info: false,
            complication_info: false,
            dist_series: RATE_ONLY,
            reserve_series: [true; 3],
            reserve_temperature: true,
            reserve_hide_outliers: true,
            positions_series: [true; 3],
            complication_series: [true; 3],
            hist_cumulative: false,
            reserve_info: false,
            positions_info: false,
            hist_readings: true,
            iso_view: Default::default(),
            dist: distributions::DistState::default(),
            steady_series: Default::default(),
            periods_db: false,
            fft_timing: false,
            maps_db: steady::PerPane::new(Vec::new(), false),
            show_marks: steady::MarkSwitches::new(Default::default()),
            steady_info: steady::PerPane::new(Vec::new(), false),
            scope_view: scope::View::default(),
            show_readings: true,
            readings_pinned: true,
            results_rects: [None; 2],
            pane_need: std::collections::HashMap::new(),
            panes_dragged: std::collections::HashSet::new(),
            panes_short: std::collections::HashSet::new(),
            pane_top: 0.0,
            panes: default_layout(true),
            tucks: tucked::Tucks::starting(),
            export: None,
            export_dir: None,
            sound_opts: profiles::Options::default(),
        }
    }
}

/// The strip as a live session has it, kept while an opened take is
/// fitted: its view before the fit, the fitted view, and its Rate Line
/// and Parallel Guides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LiveStrip {
    pub(super) live: StripView,
    pub(super) fitted: StripView,
    pub(super) rate_marks: [bool; 2],
}

impl PaneView {
    /// A bench's panes laid out and shown as `kept` has them (#1862, M7).
    pub(super) fn from_kept(kept: PaneSettings) -> Self {
        let mut v = Self::default();
        v.restore(kept);
        v
    }

    /// How these panes are laid out and shown, as the settings keep them:
    /// the strip as a live session has it ([`Self::live_view`]), never an
    /// opened take's fitted view.
    pub(super) fn kept(&self) -> PaneSettings {
        let [rate_line, rate_guides] = self.live_rate_marks();
        PaneSettings {
            strip: self.live_view(),
            rate_line,
            rate_guides,
            overlays: self.overlays,
            strip_temperature: self.strip_temperature,
            follow: self.follow,
            chart_series: self.chart_series,
            dist_series: self.dist_series,
            reserve_series: self.reserve_series,
            reserve_temperature: self.reserve_temperature,
            reserve_hide_outliers: self.reserve_hide_outliers,
            positions_series: self.positions_series,
            complication_series: self.complication_series,
            hist_cumulative: self.hist_cumulative,
            reserve_info: self.reserve_info,
            positions_info: self.positions_info,
            hist_readings: self.hist_readings,
            iso_view: self.iso_view,
            sound: self.sound_opts,
            steady_series: RATE_ONLY,
            steady_shown: self.steady_series.iter().map(|(v, s)| (*v, *s)).collect(),
            periods_db: self.periods_db,
            fft_timing: self.fft_timing,
            maps_db: self.maps_db.unset,
            maps_db_set: self.maps_db.saved(),
            marks: self.show_marks.saved(),
            steady_info: self.steady_info.unset,
            steady_info_set: self.steady_info.saved(),
            poise_views: self.poise_views,
            poise_info: self.poise_info,
            complication_info: self.complication_info,
            scope: self.scope_view,
            panes: Some(self.panes.clone()),
            panes_dragged: self.panes_dragged.iter().copied().collect(),
            panes_tucked: self.tucks.kept(),
            layout: LAYOUT,
            show_readings: self.show_readings,
            readings_pinned: self.readings_pinned,
        }
    }

    /// Lay out and show these panes as `kept` has them. A pane layout from
    /// another version of the app, missing a pane or holding one twice,
    /// is set aside for the starting one in the strip's direction.
    pub(super) fn restore(&mut self, kept: PaneSettings) {
        let PaneSettings {
            mut strip,
            rate_line,
            rate_guides,
            overlays,
            strip_temperature,
            follow,
            chart_series,
            dist_series,
            reserve_series,
            reserve_temperature,
            reserve_hide_outliers,
            positions_series,
            complication_series,
            hist_cumulative,
            reserve_info,
            positions_info,
            hist_readings,
            iso_view,
            sound,
            steady_series,
            steady_shown,
            periods_db,
            fft_timing,
            maps_db,
            maps_db_set,
            marks,
            steady_info,
            steady_info_set,
            poise_views,
            poise_info,
            complication_info,
            scope,
            panes,
            panes_dragged,
            panes_tucked,
            layout,
            show_readings,
            readings_pinned,
        } = kept;
        strip.set_half_width(strip.half_width_ms);
        strip.set_span(strip.span_s);
        // One left on is kept: a pane with none shown would be empty.
        let on = |s: [bool; 3]| if s.contains(&true) { s } else { RATE_ONLY };
        (self.sound_opts, self.strip, self.readings_pinned) = (sound, strip, readings_pinned);
        (self.rate_line, self.rate_guides) = (rate_line, rate_guides);
        (self.overlays, self.follow) = (overlays, follow);
        self.strip_temperature = strip_temperature;
        self.reserve_temperature = reserve_temperature;
        (self.chart_series, self.dist_series) = (on(chart_series), on(dist_series));
        // A test pane's charts may all be off: its table and words stand
        // alone (#1852).
        (self.reserve_series, self.positions_series) = (reserve_series, positions_series);
        self.reserve_hide_outliers = reserve_hide_outliers;
        (self.hist_cumulative, self.reserve_info) = (hist_cumulative, reserve_info);
        (self.positions_info, self.hist_readings) = (positions_info, hist_readings);
        (self.iso_view, self.periods_db, self.fft_timing) = (iso_view, periods_db, fft_timing);
        self.maps_db = steady::PerPane::new(maps_db_set, maps_db);
        self.show_marks = steady::MarkSwitches::new(marks);
        self.steady_info = steady::PerPane::new(steady_info_set, steady_info);
        self.steady_series = steady_series_from(steady_shown, steady_series);
        (self.complication_series, self.scope_view) = (complication_series, scope);
        (self.poise_views, self.poise_info) = (poise_views, poise_info);
        (self.complication_info, self.show_readings) = (complication_info, show_readings);
        // A layout from before the panes moved starts afresh.
        let panes = panes.filter(|_| layout >= LAYOUT);
        self.tucks = tucked::Tucks::starting();
        // One that never had the Notes pane has it tucked, as at the start.
        let new = (panes.as_ref()).is_some_and(|p| p.tiles.find_pane(&Pane::Notes).is_none());
        self.panes = match panes.map(upgraded_layout) {
            Some(mut p) if layout_is_whole(&p) => {
                self.tucks = tucked::Tucks::from_kept(panes_tucked, &mut p.tiles);
                if new {
                    self.tucks.tuck_notes();
                }
                self.panes_dragged = panes_dragged.into_iter().collect();
                p
            }
            _ => {
                self.panes_dragged.clear();
                default_layout(self.strip.horizontal)
            }
        };
    }

    /// The Power Reserve pane's charts switched on.
    pub(super) fn reserve_shown(&self) -> reserve::Shown {
        let [rate, amplitude, beat_error] = self.reserve_series;
        [rate, amplitude, beat_error, self.reserve_temperature]
    }

    /// Whether `pane` is shown: among the panes, or as a tab on an edge.
    pub(super) fn shows(&self, pane: Pane) -> bool {
        pane_visible(&self.panes.tiles, pane) || self.tucks.has_tab(pane)
    }

    /// Whether `pane` is drawn when its row is: a tucked one only while it
    /// is out.
    pub(super) fn draws(&self, pane: Pane) -> bool {
        pane_visible(&self.panes.tiles, pane) || self.tucks.out_from(pane).is_some()
    }

    /// The strip's view a live session goes back to: the person's own
    /// width and length from before a take was fitted, each unless they
    /// set it by hand since, which stays (Hugh).
    pub(super) fn live_view(&self) -> StripView {
        let mut v = self.strip;
        if let Some(s) = self.live_strip {
            if v.half_width_ms == s.fitted.half_width_ms {
                v.half_width_ms = s.live.half_width_ms;
            }
            if v.span_s == s.fitted.span_s {
                v.span_s = s.live.span_s;
            }
        }
        v
    }

    /// Rate Line and Parallel Guides as a live session has them: those
    /// from before an opened take, kept for the next run of the app.
    pub(super) fn live_rate_marks(&self) -> [bool; 2] {
        self.live_strip
            .map_or([self.rate_line, self.rate_guides], |s| s.rate_marks)
    }
}
