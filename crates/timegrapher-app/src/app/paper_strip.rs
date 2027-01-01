//! The Paper Strip pane: its trend, settings, fit and input.

use super::*;
use std::sync::Arc;
use timegrapher_core::beats::Beat;
use timegrapher_core::live::{in_spans, unheard_spans};
use timegrapher_core::steady_views;
use timegrapher_core::temperature::log::Log;

/// The Length field's width: holds the longest length whole, Fit's 80
/// hours to its latest beat as 79:59:59, its last digit clear of the ⏷
/// (#1976).
pub(super) const LENGTH_FIELD_W: f32 = 112.0;

/// What the strip says over beats heard where no watch is (#2177).
const POSSIBLE_BEATS: &str = "Possible Beats";

/// The Length field's hover's last line, fitted on a run-down (Hugh, #2740).
pub(super) const FITTED_SHORT: &str = "Fitted, the strip ends at the watch's last beat heard. \
     The take's length, on the Listen card, runs on to the end of its sound.";

impl TimegrapherApp {
    /// Show the whole session so far along the strip, ending at its latest
    /// beat, and keep it so as beats arrive: Fit on.
    pub(super) fn fit_strip(&mut self) {
        // Still paper has nothing to fit: its Length is the lap.
        if self.bench.panes_view.strip.still {
            return;
        }
        self.bench.panes_view.strip_fit = true;
        self.follow_fit();
    }

    /// An opened take shows whole: the strip's length fits all of it, and
    /// its width is the narrowest of the offered widths that holds every
    /// beat without wrapping. The beats are centred between the earliest
    /// and the latest, or, with Auto-Centre on, the newest stay on the
    /// centre line as it keeps them. The odd stray dot (one beat in a
    /// thousand at each end) is left out of the width, so one bad
    /// detection can't flatten the trace. The view before is kept for the
    /// next Listen. So are Rate Line and Parallel Guides, which an opened
    /// take starts with off: they follow the newest seconds' rate, which
    /// says little about the take as a whole (Peter, #1968). Either can be
    /// turned on for the take.
    pub(super) fn fit_take(&mut self) {
        let before = (
            self.bench.panes_view.strip,
            [
                self.bench.panes_view.rate_line,
                self.bench.panes_view.rate_guides,
            ],
        );
        if self.bench.panes_view.live_strip.is_none() {
            self.bench.panes_view.live_fit = self.bench.panes_view.strip_fit;
        }
        self.fit_view();
        let (live, rate_marks) = self
            .bench
            .panes_view
            .live_strip
            .map_or(before, |s| (s.live, s.rate_marks));
        self.bench.panes_view.live_strip = Some(pane_view::LiveStrip {
            live,
            fitted: self.bench.panes_view.strip,
            rate_marks,
        });
        [
            self.bench.panes_view.rate_line,
            self.bench.panes_view.rate_guides,
        ] = [false; 2];
    }

    /// The strip's view a live session goes back to
    /// ([`pane_view::PaneView::live_view`]).
    pub(super) fn live_view(&self) -> StripView {
        self.bench.panes_view.live_view()
    }

    /// A new take, a test, or listening after an opened take: the strip
    /// goes back to its live view and its Rate Line and Parallel Guides,
    /// and Fit to how it was if the length does.
    pub(super) fn restore_live_strip(&mut self) {
        if matches!(self.bench.panes_view.live_strip, Some(s) if s.fitted.span_s == self.bench.panes_view.strip.span_s)
        {
            self.bench.panes_view.strip_fit = self.bench.panes_view.live_fit;
        }
        if let Some(s) = self.bench.panes_view.live_strip {
            [
                self.bench.panes_view.rate_line,
                self.bench.panes_view.rate_guides,
            ] = s.rate_marks;
        }
        self.bench.panes_view.strip = self.live_view();
        self.bench.panes_view.live_strip = None;
    }

    /// Fit the strip's length and width to the take on show.
    fn fit_view(&mut self) {
        self.fit_strip();
        let Some(live) = &self.bench.recording.live else {
            return;
        };
        let Some(bph) = live.bph() else { return };
        let period = 3600.0 / bph as f64;
        // Fit's width holds the watch's beats alone: the stand's noise,
        // where no reading hears a watch, is left out (#2177).
        let unheard = self.strip_unheard();
        let watch = |b: &&Beat| !in_spans(&unheard, b.time);
        let beats = live.beats();
        let breaks = self.bench.take.take_breaks.as_deref().unwrap_or_default();
        let clock = self.take_rate_clock();
        let centred = if self.bench.panes_view.follow {
            Anchor::centre_on_true(beats, period, 8, breaks, clock)
        } else {
            Anchor::centre_on_true(&beats[..beats.len().min(16)], period, 16, breaks, clock)
        };
        let Some(anchor) = centred else { return };
        let mut leads: Vec<f64> = beats
            .iter()
            .filter(watch)
            .map(|b| anchor.lead_on_true(b, period, breaks, clock))
            .collect();
        if leads.is_empty() {
            return;
        }
        leads.sort_by(f64::total_cmp);
        let stray = leads.len() / 1000;
        let (lo, hi) = (leads[stray], leads[leads.len() - 1 - stray]);
        let (anchor, half) = if self.bench.panes_view.follow {
            (anchor, lo.abs().max(hi.abs()))
        } else {
            // An earlier anchor time makes every beat read later by as
            // much, which puts the middle of the spread on the centre line.
            let mid = (lo + hi) / 2.0;
            let shifted = Anchor {
                time: anchor.time - mid / 1000.0,
                ..anchor
            };
            (shifted, (hi - lo) / 2.0)
        };
        self.bench.recording.anchor = Some(anchor);
        // A little room at the edges, so the outermost dots aren't cut.
        let need = half * 1.1;
        let width = WIDTHS
            .iter()
            .copied()
            .find(|&w| w >= need)
            .unwrap_or(StripView::MAX_HALF_WIDTH_MS);
        self.bench.panes_view.strip.set_half_width(width);
    }

    /// Where no reading of the take on show hears a watch (core's
    /// `live::unheard_spans` over the charts' readings): its beats are the
    /// stand's noise, drawn faintly as possible beats and left out of
    /// what the strip fits to (#2177). None while listening, when the
    /// newest beats have no reading yet.
    pub(super) fn strip_unheard(&self) -> Vec<(f64, f64)> {
        match &self.bench.recording.live {
            Some(live) if !self.running() => unheard_spans(
                &self.bench.results.trend,
                self.charted_average_s(),
                live.duration_s(),
            ),
            _ => Vec::new(),
        }
    }

    /// An opened take's charts read after it opened (#1014): the strip
    /// fitted again, now that where the watch is heard is known, unless
    /// its view was changed since it was fitted (#2177).
    pub(super) fn refit_opened(&mut self) {
        match self.bench.panes_view.live_strip {
            Some(s) if s.fitted == self.bench.panes_view.strip && !self.running() => {
                self.fit_view();
                self.bench.panes_view.live_strip = Some(pane_view::LiveStrip {
                    fitted: self.bench.panes_view.strip,
                    ..s
                });
            }
            _ => {}
        }
    }

    /// The take's span on every stacked time pane's axis, the fitted
    /// strip's, the charts' and Readings Over Time's: from its start to its
    /// end or now. While listening, the paper's newest moment
    /// ([`Self::paper_latest_s`]) or its newest reading, whichever is later
    /// (a reading's time is its window's end). None before there is any
    /// (Hugh, #1252). Stopped or opened, the paper's end alone
    /// ([`Self::paper_latest_s`]), so Fit on and off end alike (#2861). A
    /// reading after a run-down's last beat still holds the watch's beats
    /// in its window and is heard, but past that beat it describes nothing
    /// new, so the span never runs on to it (#2373, Norm on #2351, #2845).
    pub(super) fn take_span(&self) -> Option<(f64, f64)> {
        let end = if self.running() {
            let last_reading = self.bench.results.trend.last().map_or(0.0, |p| p.t);
            last_reading.max(self.paper_latest_s())
        } else {
            self.paper_latest_s()
        };
        (end > 0.0).then_some((0.0, end))
    }

    /// The run of readings the time panes draw: stopped or opened, those
    /// up to the take's end (`take`, [`Self::take_span`]), so a reading
    /// whose window ends past a run-down's last beat neither draws past the
    /// strip's end nor stretches the charts' axis beyond it (#2845).
    /// While listening, all of them.
    pub(super) fn trend_in_span(&self, take: Option<(f64, f64)>) -> &[TrendPoint] {
        let trend = &self.bench.results.trend;
        match take.filter(|_| !self.running()) {
            Some((_, end)) => &trend[..trend.partition_point(|p| p.t <= end)],
            None => trend,
        }
    }

    /// The paper's newest moment, s. While listening: the newest beat, or
    /// once beats stop, the sound the engine has finished with
    /// ([`LiveAnalyzer::settled_s`]), so the paper moves on though no beat
    /// comes, as a printing timegrapher's does, while a beating watch's
    /// newest beat stays at the edge (#2335, #2125; Hugh on #2373).
    /// Stopped or opened: the strip's end, the watch's last beat or a later
    /// return after a dropout (core's one rule,
    /// [`timegrapher_core::beats::last_strip_beat_s`], #2861), else the
    /// sound's end. Just stopped, once its Stop read is done, that read's
    /// end, where the take's file opens: live leaves the last part-second
    /// to a pass that never comes (#3390). The cards' readings end at the
    /// watch's last beat ([`timegrapher_core::beats::last_watch_beat_s`]),
    /// which is that beat but for such a return (Walter and Vernon on
    /// #2373).
    pub(super) fn paper_latest_s(&self) -> f64 {
        let Some(live) = &self.bench.recording.live else {
            return 0.0;
        };
        if !self.running() {
            let end_of = |l: &LiveAnalyzer| {
                timegrapher_core::beats::last_strip_beat_s(l.beats())
                    .unwrap_or_else(|| l.duration_s())
            };
            return self
                .stopped_take()
                .and_then(|s| self.bench.session.elapsed_of(end_of(&s.live)))
                .unwrap_or_else(|| end_of(live));
        }
        live.settled_s().max(self.latest_s())
    }

    /// Whether the strip is moved back off its newest moment, at `end`.
    pub(super) fn strip_looking_back(&self, end: f64) -> bool {
        self.bench.panes_view.strip_end.is_some() && end < self.paper_latest_s() - 0.5
    }

    /// The time at the strip's newest edge: with Fit on, the take's end,
    /// as the charts under it end (#1256).
    pub(super) fn strip_end_s(&self) -> f64 {
        let latest = if self.strip_fitted() {
            self.take_span().map_or(0.0, |(_, end)| end)
        } else {
            self.paper_latest_s()
        };
        self.bench
            .panes_view
            .strip_end
            .unwrap_or(latest)
            .min(latest)
    }

    /// Fit is on and the paper moves: still paper has nothing to fit, so
    /// Fit waits greyed until the paper moves again.
    pub(super) fn strip_fitted(&self) -> bool {
        self.bench.panes_view.strip_fit && !self.bench.panes_view.strip.still
    }

    /// The stretches the strip draws faintly, each with what the ticker
    /// says over it: every settling, as the engine culls it
    /// ([`Self::settlings`]), and during and after a Positions
    /// Test the rest of the time it didn't use. Settling wins where the
    /// two overlap: what is shaded as settling is not read, and what is
    /// culled is shaded (Hugh).
    pub(super) fn strip_settles(&self) -> Vec<(f64, f64, &'static str)> {
        let mut settling = self.settlings_marked();
        // A stretch that ended within its Settle is one settle band, live
        // as opened (Hugh 102 on #2159): an opened take's session file
        // gives it as settling; live, the opening stretch the watch was
        // handled in has no move to settle it. Drawn only: what the
        // engine reads is unchanged.
        let all: Vec<(f64, f64)> = settling.iter().copied().chain(self.strip_ended()).collect();
        settling = timegrapher_core::session::with_holes(&[], &all);
        let rest = self
            .bench
            .test
            .guided_unused
            .iter()
            .filter(|s| s.2 != guided::SETTLING)
            .flat_map(|&(a, b, kind)| {
                crate::strip::showing(a, b, settling.iter().copied())
                    .into_iter()
                    .map(move |(x, y)| (x, y, kind))
            });
        let mut out: Vec<(f64, f64, &'static str)> = settling
            .iter()
            .map(|&(a, b)| (a, b, guided::SETTLING))
            .chain(rest)
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// The stretches of the track that ended within their Settle
    /// ([`Self::ended_in_settle`]): start and end. None in a guided test,
    /// which marks its own settling.
    pub(super) fn strip_ended(&self) -> Vec<(f64, f64)> {
        if self.in_test() {
            return Vec::new();
        }
        self.ended_in_settle()
            .into_iter()
            .map(|(a, b, _)| (a, b))
            .collect()
    }

    /// The stretches the strip draws faintly, each with what it is: with
    /// no regular beat yet, the stretch `guessing` on show, all possible
    /// beats; else [`Self::strip_settles`], and where no reading hears a
    /// watch ([`Self::strip_unheard`]) possible beats too, drawn as faintly
    /// as the beats the readings leave out (#2177).
    pub(super) fn strip_faint(
        &self,
        guessing: Option<(f64, f64)>,
    ) -> Vec<(f64, f64, &'static str)> {
        if let Some((from, to)) = guessing {
            return vec![(from, to, POSSIBLE_BEATS)];
        }
        let mut out = self.strip_settles();
        let unheard = self.strip_unheard().into_iter();
        out.extend(unheard.map(|(a, b)| (a, b, POSSIBLE_BEATS)));
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// The strip settings' Draw Over the Strip switches: Rate, Amplitude,
    /// Beat Error, and the temperature, greyed where none was logged.
    fn strip_overlays(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        let warm = self.has_temperature_log();
        let view = &mut self.bench.panes_view;
        let (overlays, temperature) = (&mut view.overlays, &mut view.strip_temperature);
        for (icon, name) in [
            (Icon::Rate, "Rate"),
            (Icon::Amplitude, "Amplitude"),
            (Icon::BeatError, "Beat Error"),
            (Icon::Temperature, TEMPERATURE),
        ] {
            theme::note_icon(ui, icon, &format!("Draw Over the Strip: {name}"));
        }
        theme::bar_item(ui, "Draw Over the Strip", |ui| {
            let over = "Readings drawn as lines over the beats against the same time, each \
                        on its own scale";
            // Rate, Amplitude, Beat Error, as everywhere; `overlays` keeps
            // its own order (amplitude, rate, beat error) for old settings.
            let lines = [
                (
                    1,
                    Icon::Rate,
                    pal.trace_rate,
                    "Rate",
                    "The rate readings as a magenta line against the same time, on their own \
                     scale",
                ),
                (
                    0,
                    Icon::Amplitude,
                    pal.trace_amplitude,
                    "Amplitude",
                    "The amplitude readings as a violet line against the same time, on \
                     their own scale",
                ),
                (
                    2,
                    Icon::BeatError,
                    pal.trace_beat_error,
                    "Beat Error",
                    "The beat error readings, from the unlock, as an amber line against the \
                     same time, on their own scale",
                ),
            ];
            if theme::in_toolbar(ui) {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, icon, colour, name, hint) in lines {
                    if theme::icon_toggle(ui, icon, overlays[i], colour)
                        .on_hover_text(format!("Draw Over the Strip: {name}: {hint}"))
                        .clicked()
                    {
                        overlays[i] = !overlays[i];
                    }
                }
                let over = |hint| format!("Draw Over the Strip: {TEMPERATURE}: {hint}");
                let clicked = ui
                    .add_enabled_ui(warm, |ui| {
                        let (icon, grey) = (Icon::Temperature, pal.text_secondary);
                        theme::icon_toggle(ui, icon, *temperature, grey)
                            .on_hover_text(over(TEMPERATURE_HINT))
                            .on_disabled_hover_text(over(NOT_LOGGED))
                            .clicked()
                    })
                    .inner;
                *temperature ^= clicked;
            } else {
                ui.label(RichText::new("Draw Over the Strip").strong())
                    .on_hover_text(over);
                for (i, _, _, name, hint) in lines {
                    theme::switch_row(ui, name, &mut overlays[i], hint);
                }
                let hint = if warm { TEMPERATURE_HINT } else { NOT_LOGGED };
                ui.add_enabled_ui(warm, |ui| {
                    theme::switch_row(ui, TEMPERATURE, temperature, hint)
                });
            }
        });
    }

    /// The Length field's hover. Fitted on a stopped or opened take whose
    /// sound ran on after Fit's end, the watch's last beat (a run-down:
    /// readings after it heard no watch), it says where the strip ends
    /// (Norm on #2351; Hugh's words). Told by those readings, not by
    /// comparing rounded lengths, so a watch heard to the end whose last
    /// beat rounds a second short never reads as one.
    pub(super) fn strip_length_hint(&self) -> String {
        let hint = format!(
            "Time shown along the strip, such as 30 s, 5 min or 2 h, and no less than \
             {}: type it, or pick one with ⏷. Cmd (Mac) or Ctrl and the mouse wheel on \
             the strip change it too, out to the whole take.",
            fields::duration(StripView::MIN_SPAN_S)
        );
        let fit_end = self.take_span().map_or(0.0, |(_, end)| end);
        let short = self
            .bench
            .results
            .trend
            .iter()
            .any(|p| !p.heard && p.t > fit_end);
        if self.strip_fitted() && !self.running() && short {
            format!("{hint}\n\n{FITTED_SHORT}")
        } else {
            hint
        }
    }

    /// The strip settings' Width and Length fields and the Fit switch.
    pub(super) fn strip_span_fields(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        theme::tool_field(
            ui,
            "Width",
            "Milliseconds either side of the centre line: type it, or pick one with ⏷. \
             Alt (Option on a Mac) and the mouse wheel on the strip change it too.",
            |ui| {
                let mut w = self.bench.panes_view.strip.half_width_ms;
                let (_, changed) = fields::combo(
                    ui,
                    "width",
                    &mut w,
                    StripView::MIN_HALF_WIDTH_MS..=StripView::MAX_HALF_WIDTH_MS,
                    &HALF_WIDTH,
                    &WIDTHS,
                    width_label,
                    "",
                    // Holds the widest width whole, such as ±888.8 ms.
                    112.0,
                );
                if changed {
                    self.bench.panes_view.strip.set_half_width(w);
                }
            },
        );
        theme::tool_field(ui, "Length", &self.strip_length_hint(), |ui| {
            let mut s = self.bench.panes_view.strip.span_s;
            let (_, changed) = fields::combo(
                ui,
                "span",
                &mut s,
                StripView::MIN_SPAN_S..=StripView::MAX_SPAN_S,
                &DURATION,
                &SPANS,
                fields::duration,
                "",
                LENGTH_FIELD_W,
            );
            if changed {
                self.bench.panes_view.strip_fit = false;
                self.bench.panes_view.strip.set_span(s);
            }
        });
        let mut fit = self.strip_fitted();
        if theme::tool_switch_unless(
            ui,
            Icon::Fit,
            pal.accent,
            "Fit",
            &mut fit,
            "Show the whole session along the strip, up to its latest beat (its last 80 hours \
             when it is longer), and keep it in view as beats arrive. Zooming or dragging the \
             strip's time turns it off.",
            self.bench
                .panes_view
                .strip
                .still
                .then_some("The paper is still, so there's nothing to fit"),
        ) {
            if fit {
                self.fit_strip();
            } else {
                self.bench.panes_view.strip_fit = false;
            }
        }
    }

    /// The strip settings' Mask tool and Position Brush, which exclude each
    /// other.
    fn strip_mask_brush(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        let live = self.bench.recording.live.is_some();
        theme::note_icon(ui, Icon::Masks, "Mask");
        theme::bar_item(ui, "Mask", |ui| {
            ui.add_enabled_ui(live, |ui| {
                if theme::in_toolbar(ui) {
                    let r =
                        theme::icon_toggle(ui, Icon::Masks, self.bench.take.masking, pal.accent);
                    if r.clicked() {
                        self.bench.take.masking = !self.bench.take.masking;
                    }
                    r.on_hover_text(format!("Mask: {MASK_HINT}{}", self.masked_words()))
                        .on_disabled_hover_text(
                            "Mask: Nothing to mask yet. Listen, or open a recording.",
                        );
                } else {
                    theme::switch_row(ui, "Mask", &mut self.bench.take.masking, MASK_HINT);
                }
            });
        });
        // The Mask tool and the Position Brush exclude each other.
        if self.bench.take.masking {
            self.bench.take.brush = None;
        }
        theme::note_icon(ui, Icon::Highlighter, "Position Brush");
        theme::bar_item(ui, "Position Brush", |ui| self.brush_control(ui, live));
        if self.bench.take.brush.is_some() {
            self.bench.take.masking = false;
        }
    }

    /// The strip settings' Direction: Down or Across. In the toolbar one
    /// arrow shows the way the paper runs and a click turns it (Hugh, on
    /// #2170, so the row fits Still Paper and Time of Day at 1000 pt); in
    /// the "…" menu the choice keeps its words.
    fn strip_direction(&mut self, ui: &mut egui::Ui) {
        let mut h = self.bench.panes_view.strip.horizontal;
        theme::tool_choice(
            ui,
            "Direction",
            "Direction the paper runs: Down or Across",
            &mut h,
            &[
                (
                    false,
                    Icon::ArrowDown,
                    "Down",
                    "Newest beats at the top, the strip beside the charts",
                ),
                (
                    true,
                    Icon::ArrowRight,
                    "Across",
                    "Newest beats at the right, the strip above the charts",
                ),
            ],
        );
        if h != self.bench.panes_view.strip.horizontal {
            self.bench.panes_view.strip.horizontal = h;
            self.relayout(h);
        }
    }

    /// The strip settings' Still Paper switch, after Direction (Hugh: a
    /// toggle, so the row fits at 1000 pt).
    fn strip_paper(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        let hint = if self.bench.panes_view.strip.still {
            "On. The pen wraps every Length; Fit is off"
        } else {
            "Hold the paper still and sweep the pen across it, wrapping every Length"
        };
        theme::tool_switch(
            ui,
            Icon::StillPaper,
            pal.accent,
            "Still Paper",
            &mut self.bench.panes_view.strip.still,
            hint,
        );
    }

    /// The strip settings' Time of Day switch, after Still Paper: the
    /// paper's own switches sit and fold together (Hugh, on #2170). Never
    /// greyed: a setting kept between runs, it can be set before a take.
    fn strip_time_of_day(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        let hint = self.strip_time_of_day_hint(ui.ctx());
        theme::tool_switch(
            ui,
            Icon::TimeOfDay,
            pal.accent,
            "Time of Day",
            &mut self.bench.panes_view.strip.clock,
            hint,
        );
    }

    /// Time of Day's hover: what it does, or, on for a take whose start
    /// isn't known, that only the take's own time shows.
    pub(super) fn strip_time_of_day_hint(&self, ctx: &egui::Context) -> &'static str {
        if self.bench.panes_view.strip.clock
            && self.bench.recording.live.is_some()
            && self.strip_wall(ctx).is_none()
        {
            "On. This take's start time isn't known, so only its own time shows"
        } else {
            "Write the time of day on this computer's clock under the strip's time labels, \
             and beside the cursor's time"
        }
    }

    pub(super) fn strip_settings(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        self.strip_overlays(ui, pal);
        theme::bar_gap(ui);
        self.strip_span_fields(ui, pal);
        theme::bar_gap(ui);
        if theme::tool_button(
            ui,
            Icon::Truing,
            "Centre",
            "Put the latest beats on the centre line",
            None,
        ) {
            self.centre();
        }
        theme::tool_switch(
            ui,
            Icon::AutoCentre,
            pal.accent,
            "Auto-Centre",
            &mut self.bench.panes_view.follow,
            "Keep the newest beats on the centre line and slide the rest",
        );
        theme::bar_gap(ui);
        theme::tool_switch(
            ui,
            Icon::RateLine,
            pal.trace_rate,
            "Rate Line",
            &mut self.bench.panes_view.rate_line,
            "Draw the Rate reading as a magenta line over the beats it was fitted to, to check \
             that it follows the dots",
        );
        theme::tool_switch(
            ui,
            Icon::Rails,
            pal.trace_rate,
            "Parallel Guides",
            &mut self.bench.panes_view.rate_guides,
            "Faint lines at the Rate reading's slope across the whole strip, so it is easy \
             to see whether the dots run parallel to it. They show with or without the Rate \
             Line.",
        );
        theme::bar_gap(ui);
        self.strip_mask_brush(ui, pal);
        theme::bar_gap(ui);
        self.strip_direction(ui);
        self.strip_paper(ui, pal);
        self.strip_time_of_day(ui, pal);
        theme::bar_gap(ui);
        self.export_button(ui, Pane::Strip);
    }

    /// The run kept for the whole take from `from` to `end`, how far apart
    /// its readings are, and whether it is close enough there for a strip
    /// of that window.
    fn kept_trend(&self, from: f64, end: f64) -> (&[TrendPoint], f64, bool) {
        let step = strip_step(end - from);
        // In time order, so a long take's run is not walked every frame.
        let run = &self.bench.results.trend;
        let run = &run[run.partition_point(|p| p.t < from)..];
        let kept = &run[..run.partition_point(|p| p.t <= end)];
        let spacing = if kept.len() > 1 {
            (kept[kept.len() - 1].t - kept[0].t) / (kept.len() - 1) as f64
        } else {
            f64::INFINITY
        };
        // The kept run serves only with no hole in it: one worked out
        // again while listening is sparse up to then and dense since, and
        // its average spacing hides the stretch with none.
        let around = (
            self.bench.results.trend.first().map_or(from, |p| p.t),
            self.bench.results.trend.last().map_or(end, |p| p.t),
        );
        let quiet = self.settlings(f64::MAX);
        let serves =
            spacing <= 2.0 * step && widest_hole(kept, from, end, around, &quiet) <= 2.0 * step;
        (kept, spacing, serves)
    }

    /// The readings drawn over the strip, `along` pixels long, from `from`
    /// to `end`, and whether they are thinned. A run with far more readings
    /// than the strip can show is thinned to what it can, and stands until
    /// it is read again or the paper has moved far enough to see: drawn
    /// whole for every frame, two days of readings left the window well
    /// behind the mouse (#3494).
    pub(super) fn strip_lines(
        &mut self,
        (from, end): (f64, f64),
        along: f64,
        pal: &theme::Palette,
    ) -> (Arc<Vec<strip::Overlay>>, bool) {
        let column = strip::lines::column_s(end - from, along);
        let log = self.temperature_log();
        let on = self.bench.panes_view.strip_temperature;
        let log = Some(log).filter(|l| on && !l.is_empty());
        let key = LinesKey {
            rows: log.as_ref().map(|l| l.len()),
            run: self.bench.results.trend_run,
            on: self.bench.panes_view.overlays,
            color: pal.trace_rate,
            column: column.to_bits(),
        };
        let stands = match self.running() {
            true => strip::stands_s(end - from, along),
            false => 0.0,
        };
        if let Some(k) = &self.bench.results.strip_lines {
            let holds = (from - k.from).abs() <= stands && (end - k.end).abs() <= stands;
            if k.key == key && holds {
                return (k.lines.clone(), true);
            }
        }
        let warm = log.map(|log| temperature_drawn(&log, from, end, pal));
        let (kept, _, serves) = self.kept_trend(from, end);
        let most = warm.as_ref().map_or(0, |w| w.points.len()).max(kept.len());
        if serves && most as f64 > strip::lines::most_whole(along) {
            let mut lines = strip_overlays_drawn(key.on, kept, from, end, pal);
            lines.extend(warm);
            for l in &mut lines {
                l.points = strip::lines::thinned(&l.points, column);
            }
            let lines = Arc::new(lines);
            self.bench.results.strip_lines = Some(StripLines {
                key,
                from,
                end,
                lines: lines.clone(),
            });
            return (lines, true);
        }
        self.bench.results.strip_lines = None;
        let (trend, _) = self.strip_trend(from, end, self.bench.take.average_s);
        let on = self.bench.panes_view.overlays;
        let mut lines = strip_overlays_drawn(on, &trend, from, end, pal);
        lines.extend(warm);
        // Few readings where the watch stood, but days of temperature.
        let long = |l: &strip::Overlay| l.points.len() as f64 > strip::lines::most_whole(along);
        let thinned = lines.iter().any(long);
        if thinned {
            for l in &mut lines {
                l.points = strip::lines::thinned(&l.points, column);
            }
        }
        (Arc::new(lines), thinned)
    }

    /// The readings averaged over `seconds` for the strip's window from
    /// `from` to `end`, and how far apart they are. The run kept for the
    /// whole take serves when it is close enough there; a long take opened
    /// whole keeps one only every take/4000 s (6.7 s over 7½ hours), too
    /// sparse for a short strip, so they are worked out afresh.
    pub(super) fn strip_trend(
        &mut self,
        from: f64,
        end: f64,
        seconds: f64,
    ) -> (Vec<TrendPoint>, f64) {
        let step = strip_step(end - from);
        let (kept, spacing, serves) = self.kept_trend(from, end);
        if serves {
            return (kept.to_vec(), spacing);
        }
        let Some(live) = &self.bench.recording.live else {
            return (kept.to_vec(), spacing.min(step));
        };
        let key = StripKey {
            from: (from / step).floor() as i64,
            to: (end / step).ceil() as i64,
            average: trend_key(seconds),
            step: step.to_bits(),
            // While listening, in whole steps: the readings lie on steps,
            // so they are worked out again as each new one comes in, and
            // the newest catch up with the sound behind them a step later.
            // Keyed on the sound itself, every block of it worked the
            // window's 70 readings out again on every frame while
            // listening with the run too sparse to serve, as after the
            // watch stops (30 ms a frame, #1825). Stopped or paused, the
            // sound's own length, so the last sound heard counts (Trevor).
            sound: if self.running() {
                (live.duration_s() / step).floor().to_bits()
            } else {
                live.duration_s().to_bits()
            },
            rev: self.bench.take.rev,
        };
        if let Some((k, pts)) = &self.bench.results.strip_points {
            if *k == key {
                return (pts.iter().map(|(p, _)| *p).collect(), step);
            }
        }
        // A reading already worked out stands while what it rests on does:
        // a slow computer spent every frame on the whole window's again,
        // listening (#3494) and looking back on a long opened take (#4295).
        let old = match self.bench.results.strip_points.take() {
            Some((k, pts)) if k.same_readings(&key) => pts,
            _ => Vec::new(),
        };
        let mut old = old.into_iter().peekable();
        let mut pts = Vec::new();
        for i in key.from..=key.to {
            let t = i as f64 * step;
            if t > live.duration_s() + 1e-9 {
                break;
            }
            while old.next_if(|(p, _)| p.t < t).is_some() {}
            if t > 0.0 && self.bench.session.replay_reading_allowed(t) {
                let (live, at) = match self.stopped_take() {
                    Some(s) => (&s.live, self.bench.session.sound_at(t)),
                    None => (live, Some(t)),
                };
                let Some(at) = at else { continue };
                let on = live.rests_on(at, seconds);
                let had = old.next_if(|(p, was)| p.t == t && on.is_some() && *was == on);
                pts.push(
                    had.unwrap_or_else(|| (TrendPoint::of(t, &live.reading_at(at, seconds)), on)),
                );
            }
        }
        let shown = pts.iter().map(|(p, _)| *p).collect();
        self.bench.results.strip_points = Some((key, pts));
        (shown, step)
    }

    /// The line over the strip as shown (see [`strip_note`]). With no beat
    /// at all, the cards' wait leads it, so the strip and the cards say one
    /// verdict (#2044); it counts the faint dots in view, so it says what is
    /// drawn: on pure silence only the peak as the microphone opens
    /// (#2053). Beats regular but no run long enough to read: the strip
    /// shows them, and says what a reading needs (Walter 46 on #2311). One
    /// side's beats alone: the cards' words over them, another beat rate
    /// heard included (#4355).
    pub(super) fn strip_note_shown(
        &self,
        guessing: bool,
        candidates: &[Beat],
        looking_back: bool,
        end: f64,
    ) -> Option<String> {
        let reading = match looking_back {
            true => self.reading(),
            false => self.card_reading(),
        };
        if !guessing && !looking_back {
            use timegrapher_core::measure::{too_short_need_text, NoWatchReason};
            match reading.as_ref().and_then(super::readouts::no_watch_reason) {
                Some(NoWatchReason::TooShort) => return Some(too_short_need_text()),
                Some(NoWatchReason::EverySecondBeat) => {
                    return self.cards_unheard().map(|(title, _)| format!("{title}."))
                }
                _ => {}
            }
        }
        // The cards' wait, as they say it: with no regular beat yet, or
        // once the beats stop mid take (#2125). With beats that keep no
        // rate in a take that is over, nothing more will come (#2777).
        let over = guessing && !self.running();
        // Silent since its Settle, nothing is read (#4090).
        let silent =
            self.settling_left().is_none() && self.settle_left_at(self.settle_asked_s()).is_some();
        let wait = reading
            .and_then(|r| self.waiting(Some(&r)))
            .or_else(|| silent.then(|| self.waiting(None)).flatten())
            .map(|(title, _)| title)
            .or_else(|| over.then(|| "No regular beat was found anywhere in this take".into()));
        let dots = dots_in_view(candidates, end - self.bench.panes_view.strip.span_s, end);
        strip_note(guessing, (wait.as_deref(), dots), looking_back, end)
    }

    pub(super) fn strip_pane(&mut self, ui: &mut egui::Ui) {
        // Before there is a take to show, or while nothing in it beats
        // regularly: where things stand, in the strip's place.
        if self.bench.recording.live.is_none() || self.mic_session_set_aside() {
            // Scrolling where the strip is too short for it, never cut off.
            crate::theme::scroll(egui::ScrollArea::vertical())
                .id_salt("empty state")
                .auto_shrink([false, false])
                .show(ui, |ui| self.empty_state(ui));
            return;
        }
        // No regular beat yet: the peaks heard, faint, if any.
        let guessing = self.no_watch_yet();
        let candidates = match &self.bench.recording.live {
            Some(l) if guessing => l.candidates(),
            _ => Vec::new(),
        };
        if guessing && candidates.is_empty() {
            return self.no_watch(ui);
        }
        self.note_need(ui, Pane::Strip, STRIP_MIN_H);
        self.follow_fit();
        if self.bench.panes_view.follow {
            self.centre();
        }
        let end = self.strip_end_s();
        let looking_back = self.strip_looking_back(end);
        let note = self.strip_note_shown(guessing, &candidates, looking_back, end);
        let from = end - self.bench.panes_view.strip.span_s - 5.0;
        let along = match self.bench.panes_view.strip.horizontal {
            true => ui.available_width(),
            false => ui.available_height(),
        };
        // In the screen's own pixels, which may be finer than points.
        let along = f64::from(along * ui.ctx().pixels_per_point());
        let (lines, thinned) = self.strip_lines((from, end), along, theme::pal(ui));
        let live = &self.bench.recording.live;
        let Some(live) = live else { return };
        let period = super::scope_panes::beat_s_at(live, end);
        let rate_line = self.strip_rate_line();
        let bands = self.position_bands();
        let (track, painted) = self.strip_tracks();
        let settles = self.strip_faint(guessing.then_some((from, end + 1.0)));
        let ended = self.strip_ended();
        let not_known = self.not_known_shown();
        let masked = [self.masked_drawn(), Vec::from_iter(not_known)].concat();
        let masked = timegrapher_core::session::with_holes(&masked, &[]);
        let overlays: &[strip::Overlay] = if guessing { &[] } else { &lines };
        let rate_line = rate_line.filter(|_| !guessing);
        let wall = self.strip_wall(ui.ctx());
        let extras = strip::Extras {
            note: note.as_deref(),
            rate_line,
            line: self.bench.panes_view.rate_line,
            guides: self.bench.panes_view.rate_guides,
            overlays,
            thinned,
            cursor_t: self.bench.panes_view.cursor_t,
            gutter: theme::time_gutter(ui.ctx()),
            bands: &bands,
            settles: &settles,
            measured: &self.bench.test.guided_measured,
            masked: &masked,
            not_known,
            masking: self.bench.take.masking,
            track: &track,
            ended: &ended,
            brush: self.bench.take.brush.map(Position::code),
            painted: &painted,
            breaks: if guessing {
                &[]
            } else {
                self.bench.take.take_breaks.as_deref().unwrap_or_default()
            },
            // The clock the rate line's reading is on.
            clock: self.take_rate_clock(),
            // The peaks heard while guessing are no beats of the log.
            beats_gen: (!guessing).then(|| live.beats_gen()),
            past_gen: (!guessing && self.running()).then(|| live.past_gen()),
            wall: wall.as_ref(),
        };
        let live = &self.bench.recording.live;
        let Some(live) = live else { return };
        let candidates = numbered_candidates(&candidates, period);
        let anchor = if guessing {
            candidates.first().map(|b| strip::Anchor {
                index: b.index,
                time: b.time,
            })
        } else {
            self.bench.recording.anchor
        };
        let input = strip::draw_strip(
            ui,
            if guessing { &candidates } else { live.beats() },
            period,
            anchor,
            end,
            &self.bench.panes_view.strip,
            &extras,
            ui.available_size(),
        );
        if input.hover_t.is_some() {
            self.bench.panes_view.cursor_next = input.hover_t;
        }
        self.apply_strip_input(input, end);
    }

    /// The take on this computer's clock, for Time of Day: none with it
    /// off, or when it isn't known when the take's second 0 was. A take on
    /// the microphone began when its recording did, each break its
    /// recorder kept counted once (core's `WallClock::of_listening`,
    /// #3812); with no recording, none. One opened began when its
    /// session.json says, its breaks moving the clock on; one segment
    /// opened alone, whose second 0 is not the take's start, has none.
    pub(super) fn strip_wall(
        &self,
        ctx: &egui::Context,
    ) -> Option<timegrapher_core::time_of_day::WallClock> {
        (self.bench.panes_view.strip.clock)
            .then(|| self.take_wall(ctx))
            .flatten()
    }

    /// [`Self::strip_wall`]'s clock, whether Time of Day is on or off.
    pub(super) fn take_wall(
        &self,
        ctx: &egui::Context,
    ) -> Option<timegrapher_core::time_of_day::WallClock> {
        use timegrapher_core::breaks::{Break, Unlisted};
        use timegrapher_core::time_of_day::WallClock;
        if self.bench.recording.input != Input::File {
            let r = self.bench.session.recorder.as_ref()?;
            let breaks: Vec<Break> = r
                .breaks()
                .iter()
                .map(|b| Break {
                    audio_s: b.audio_s,
                    gap_s: b.gap_s,
                })
                .collect();
            let lost = self.bench.recording.live.as_ref()?.lost();
            let began = self.recording_began_unix()?;
            return Some(WallClock::of_listening(began, &breaks, lost));
        }
        if self.bench.take.take_unlisted == Some(Unlisted::NotTheTake) {
            return None;
        }
        let breaks = self.bench.take.take_breaks.as_deref().unwrap_or_default();
        // Its session.json read once for each take opened.
        let id = egui::Id::new("strip opened start");
        let path = &self.bench.keeping.opened_path;
        let kept: Option<(String, Option<String>)> = ctx.data(|d| d.get_temp(id));
        let start = match kept {
            Some((p, start)) if &p == path => start,
            _ => {
                // An older take keeps its start in session.json with no
                // session.toml beside it (#2558).
                let dir = compare_take::folder_of(Path::new(path));
                let start = dir.and_then(|d| library::started_utc_in(&d));
                ctx.data_mut(|d| d.insert_temp(id, (path.clone(), start.clone())));
                start
            }
        };
        WallClock::of_take(&start?, breaks)
    }

    /// The rate line the strip draws, when Rate Line or Parallel Guides
    /// is on: the guides follow its slope, so it is worked out for either.
    pub(super) fn strip_rate_line(&self) -> Option<strip::RateLine> {
        (self.bench.panes_view.rate_line || self.bench.panes_view.rate_guides)
            .then(|| self.reading_over(self.bench.take.average_s))
            .flatten()
            .and_then(|r| {
                Some(strip::RateLine {
                    from_s: r.time_s - r.span_s,
                    to_s: r.time_s,
                    rate_s_per_day: r.rate_s_per_day?,
                })
            })
    }

    /// The position track along the strip and the stretches painted with
    /// the Position Brush.
    pub(super) fn strip_tracks(&self) -> (StripTrack, Vec<(f64, f64)>) {
        // A cycled run's positions are its visits, not the session's
        // stretches (Walter 203 on #3114).
        let spans = self
            .reserve_cycle_track()
            .unwrap_or_else(|| self.bench.session.position_spans(self.bench.take.position));
        let track: StripTrack = spans
            .into_iter()
            .map(|(a, b, p)| {
                let n = self.position_names;
                (a.max(0.0), b, p.label_in(n), p.tag_in(n))
            })
            .collect();
        let painted: Vec<(f64, f64)> = self
            .bench
            .session
            .painted_spans(self.bench.take.position)
            .into_iter()
            .map(|(a, b, _)| (a, b))
            .collect();
        (track, painted)
    }

    pub(super) fn apply_strip_input(&mut self, input: StripInput, end: f64) {
        if let Some((a, b)) = input.mask {
            self.mask(a, b);
        }
        if let Some((a, b)) = input.paint {
            self.paint_position(a, b);
        }
        if let Some((was, now)) = input.move_change {
            self.move_position_change(was, now);
        }
        if let Some(t) = input.unmask_at {
            self.unmask_at(t);
        }
        if let Some(t) = input.unpaint_at {
            self.remove_painting(t);
        }
        if let Some((was, now)) = input.reshape {
            self.reshape_mask(was, now);
        }
        if input.span_factor != 1.0 || input.time_shift_s != 0.0 {
            // Zooming or panning time is the strip by hand: Fit goes off.
            self.bench.panes_view.strip_fit = false;
        }
        if input.span_factor != 1.0 {
            let was = self.bench.panes_view.strip.span_s;
            // Zoomed out no further than the take: past it is only blank
            // paper.
            let take = was.max(self.paper_latest_s());
            // Small zooms add up, while the strip shows the round length
            // nearest where they are heading.
            let from = self
                .bench
                .panes_view
                .strip_zoom_s
                .filter(|&w| round_span(w) == was)
                .unwrap_or(was);
            let wish = (from * input.span_factor).clamp(StripView::MIN_SPAN_S, take);
            self.bench.panes_view.strip_zoom_s = Some(wish);
            self.bench
                .panes_view
                .strip
                .set_span(round_span(wish).min(take));
            // Looking back, the time under the pointer stays under it;
            // live, the newest edge stays where it is, so a zoom never
            // moves the moment the cards and the Profile show.
            if let (Some(t), Some(_)) = (input.zoom_at, self.bench.panes_view.strip_end) {
                let latest = self.paper_latest_s();
                let to = t + (end - t) * self.bench.panes_view.strip.span_s / was;
                self.bench.panes_view.strip_end = if to >= latest {
                    None
                } else {
                    Some(to.max(self.bench.panes_view.strip.span_s.min(latest)))
                };
            }
        }
        if input.width_factor != 1.0 {
            self.bench
                .panes_view
                .strip
                .set_half_width(self.bench.panes_view.strip.half_width_ms * input.width_factor);
        }
        if input.time_shift_s != 0.0 {
            let latest = self.paper_latest_s();
            let to = end + input.time_shift_s;
            self.bench.panes_view.strip_end = if to >= latest {
                None
            } else {
                Some(to.max(self.bench.panes_view.strip.span_s.min(latest)))
            };
        }
        if input.lead_shift_ms != 0.0 {
            if let Some(a) = self.bench.recording.anchor.as_mut() {
                a.time += input.lead_shift_ms / 1000.0;
                // Moving the trace by hand ends auto-centring.
                self.bench.panes_view.follow = false;
            }
        }
        if input.reset {
            self.bench.panes_view.strip_end = None;
            self.centre();
        }
    }
}

/// The round strip length nearest `s`: whole seconds below 10 s, then
/// 5 s steps to 2 min, whole minutes to 2 h, then quarter hours, so the
/// Length field never reads such as 3:01 after a zoom.
fn round_span(s: f64) -> f64 {
    const STEPS: [(f64, f64); 4] = [(10.0, 1.0), (120.0, 5.0), (7200.0, 60.0), (f64::MAX, 900.0)];
    let k = STEPS
        .iter()
        .find(|(below, _)| s < *below)
        .map_or(1.0, |&(_, k)| k);
    (s / k).round() * k
}

/// The position track along the strip: (from s, to s, label, the tag a
/// stretch too narrow for its label shows).
pub(super) type StripTrack = Vec<(f64, f64, &'static str, &'static str)>;

/// How many of the faint dots fall in the strip's view, from `shown` to
/// `end` seconds (#2053).
fn dots_in_view(candidates: &[timegrapher_core::beats::Beat], shown: f64, end: f64) -> usize {
    candidates
        .iter()
        .filter(|b| (shown..=end).contains(&b.time))
        .count()
}

/// The line over the strip: what the faint dots are while no regular beat
/// is found, led by the cards' wait where there is no beat at all and
/// saying as many dots as are in view, or where the view is when looking
/// back.
fn strip_note(
    guessing: bool,
    (wait, dots): (Option<&str>, usize),
    looking_back: bool,
    end: f64,
) -> Option<String> {
    if guessing {
        let lead = wait.unwrap_or("No regular beat found yet");
        Some(match dots {
            0 => format!("{lead}."),
            1 => format!("{lead}. The faint dot is a sound that might be a beat."),
            _ => format!("{lead}. The faint dots are sounds that might be beats."),
        })
    } else if looking_back {
        Some(format!(
            "at {}, double-click for the newest beats",
            length_text(end)
        ))
    } else {
        wait.map(|w| format!("{w}."))
    }
}

/// How far apart the strip's overlay readings should be at most over a
/// window `span_s` long: fine enough to follow a swing of a few seconds
/// on a short strip, without working out more than a few hundred. Half a
/// second doubled as often as needed, so a window growing a little (Fit,
/// while listening) keeps its step and its readings where they were
/// rather than move every one on each frame (#1937).
pub(super) fn strip_step(span_s: f64) -> f64 {
    let doublings = (span_s / 400.0 / 0.5).max(1.0).log2().ceil();
    0.5 * doublings.exp2()
}

/// The longest stretch of the window from `from` to `end` that `kept`
/// (sorted by time) leaves without a reading, counting the window's ends
/// only within the run they were taken from, `run` (its first and last
/// times): before a take's first reading there is none to miss. Nor is
/// there in `quiet` (sorted, apart): while the watch settles nothing is
/// read, so a settling is no hole. Counted as one, every move of a
/// Positions Test left a hole the run never fills, and the strip worked
/// its own readings out on every frame of a live take in Fit (#1937).
fn widest_hole(
    kept: &[TrendPoint],
    from: f64,
    end: f64,
    run: (f64, f64),
    quiet: &[(f64, f64)],
) -> f64 {
    let (Some(first), Some(last)) = (kept.first(), kept.last()) else {
        return f64::INFINITY;
    };
    let lead = (from.max(run.0), first.t);
    let tail = (last.t, end.min(run.1));
    let gaps = kept.windows(2).map(|w| (w[0].t, w[1].t));
    [lead, tail]
        .into_iter()
        .chain(gaps)
        .map(|(a, b)| unquiet(a, b, quiet))
        .fold(0.0, f64::max)
}

/// The longest part of `a` to `b` outside every one of `quiet` (sorted).
fn unquiet(a: f64, b: f64, quiet: &[(f64, f64)]) -> f64 {
    let mut at = a;
    let mut widest: f64 = 0.0;
    for &(s, e) in quiet.iter().filter(|q| q.1 > a && q.0 < b) {
        widest = widest.max(s - at);
        at = at.max(e);
    }
    widest.max(b - at)
}

/// What the strip's thinned lines were worked out for, but for where the
/// paper was.
#[derive(PartialEq)]
pub(super) struct LinesKey {
    /// [`super::results::Results::trend_run`].
    run: u64,
    on: [bool; 3],
    /// How many rows the temperature drawn has, none where it isn't.
    rows: Option<usize>,
    color: egui::Color32,
    column: u64,
}

/// The strip's thinned lines ([`TimegrapherApp::strip_lines`]).
pub(super) struct StripLines {
    key: LinesKey,
    from: f64,
    end: f64,
    lines: Arc<Vec<strip::Overlay>>,
}

/// The temperature's line over the strip: its name, as its chart's.
const TEMPERATURE: &str = timegrapher_core::power_reserve::warmth::CHART.0;

/// What its switch does.
const TEMPERATURE_HINT: &str =
    "The temperature logged with the take as a grey line against the same time, on its own scale";

/// Why its switch is greyed.
const NOT_LOGGED: &str = "No temperature was logged with this take";

/// The temperature in `log` drawn over the strip, after the readings, in
/// the grey of words: it is no reading of the watch.
fn temperature_drawn(log: &Log, from: f64, end: f64, pal: &theme::Palette) -> strip::Overlay {
    strip::Overlay {
        name: TEMPERATURE,
        short: timegrapher_core::power_reserve::warmth::COLUMN.0,
        unit: " °C",
        color: pal.text_secondary,
        min_span: timegrapher_core::temperature::LEAST_SPAN_C,
        points: log.line(from, end, strip_step(end - from)),
    }
}

/// The readings drawn over the strip, in the toolbar's order: Rate,
/// Amplitude, Beat Error. `on` keeps the settings' order (amplitude, rate,
/// beat error).
fn strip_overlays_drawn(
    on: [bool; 3],
    trend: &[TrendPoint],
    from: f64,
    end: f64,
    pal: &theme::Palette,
) -> Vec<strip::Overlay> {
    let before = |t: f64| trend.partition_point(|p| p.t < t);
    let first = before(from);
    let trend = &trend[first..before(end.next_up()).max(first)];
    let series = |of| charts::line_points(trend, of);
    let mut overlays = Vec::new();
    // Rate, Amplitude, Beat Error, as the toolbar orders them.
    if on[1] {
        overlays.push(strip::Overlay {
            name: "Rate",
            short: "Rate",
            unit: " s/d",
            color: pal.trace_rate,
            min_span: 4.0,
            points: series(|p| p.rate_s_per_day),
        });
    }
    if on[0] {
        overlays.push(strip::Overlay {
            name: "Amplitude",
            short: steady_views::AMPLITUDE_SHORT,
            unit: "°",
            color: pal.trace_amplitude,
            min_span: 10.0,
            points: series(|p| p.amplitude_deg),
        });
    }
    if on[2] {
        use core_session::BeatErrorSource::{Drop, Unlock};
        for (name, short, pick, color) in [
            (
                "Beat Error from the Unlock",
                steady_views::BEAT_ERROR_UNLOCK_SHORT,
                (|p: &TrendPoint| p.beat_error_from(Unlock)) as fn(&TrendPoint) -> Option<f64>,
                pal.trace_beat_error,
            ),
            (
                "Beat Error from the Drop",
                steady_views::BEAT_ERROR_DROP_SHORT,
                (|p: &TrendPoint| p.beat_error_from(Drop)) as fn(&TrendPoint) -> Option<f64>,
                pal.trace_beat_error.gamma_multiply(0.6),
            ),
        ] {
            let points = series(pick);
            if points.iter().any(|p| p[1].is_finite()) {
                overlays.push(strip::Overlay {
                    name,
                    short,
                    unit: " ms",
                    color,
                    min_span: 0.2,
                    points,
                });
            }
        }
    }
    overlays
}

/// The possible beats numbered at the strip's beat period from the
/// first, so each lands on the strip, wrapped as the beats are.
fn numbered_candidates(
    candidates: &[timegrapher_core::beats::Beat],
    period: f64,
) -> Vec<timegrapher_core::beats::Beat> {
    candidates
        .first()
        .map(|first| {
            candidates
                .iter()
                .map(|b| timegrapher_core::beats::Beat {
                    index: first.index + ((b.time - first.time) / period).round() as i64,
                    time: b.time,
                    quality: 1.0,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Readings every half second from `a` to `b`.
    fn every_half(a: f64, b: f64) -> Vec<TrendPoint> {
        let n = ((b - a) / 0.5).round() as usize;
        (0..=n)
            .map(|i| TrendPoint {
                t: a + 0.5 * i as f64,
                rate_s_per_day: Some(1.0),
                amplitude_deg: None,
                amplitude_even_deg: None,
                amplitude_odd_deg: None,
                beat_error_unlock_ms: None,
                beat_error_ms: None,
                rate_error_s_per_day: None,
                amplitude_error_deg: None,
                beat_error_unlock_error_ms: None,
                heard: true,
            })
            .collect()
    }

    /// A stretch with none at the window's start or end, inside the take,
    /// is a hole; the window reaching past the take's own first or last
    /// reading is not.
    #[test]
    fn a_hole_at_either_end_counts_only_inside_the_take() {
        let kept = every_half(30.0, 50.0);
        assert_eq!(widest_hole(&kept, 20.0, 50.0, (0.0, 60.0), &[]), 10.0);
        assert_eq!(widest_hole(&kept, 30.0, 60.0, (0.0, 60.0), &[]), 10.0);
        assert_eq!(widest_hole(&kept, 20.0, 60.0, (30.0, 50.0), &[]), 0.5);
        assert_eq!(
            widest_hole(&[], 20.0, 60.0, (30.0, 50.0), &[]),
            f64::INFINITY
        );
    }

    /// While the watch settles nothing is read: a settling is no hole,
    /// but what of a stretch without readings lies outside one still is
    /// (#1937).
    #[test]
    fn a_settling_is_no_hole() {
        let mut kept = every_half(20.0, 40.0);
        kept.extend(every_half(70.0, 90.0));
        let run = (0.0, 100.0);
        assert_eq!(widest_hole(&kept, 20.0, 90.0, run, &[]), 30.0);
        assert_eq!(widest_hole(&kept, 20.0, 90.0, run, &[(40.0, 70.0)]), 0.5);
        // Two settlings in one gap, apart: the stretch between is a hole.
        let two = [(40.0, 50.0), (60.0, 70.0)];
        assert_eq!(widest_hole(&kept, 20.0, 90.0, run, &two), 10.0);
        // A settling that ends before the readings come back leaves the
        // rest; one at the window's end covers the tail.
        assert_eq!(widest_hole(&kept, 20.0, 90.0, run, &[(40.0, 66.0)]), 4.0);
        let end = [(40.0, 70.0), (89.0, 99.0)];
        assert_eq!(widest_hole(&kept, 20.0, 95.0, run, &end), 0.5);
        assert_eq!(widest_hole(&kept, 20.0, 95.0, run, &end[..1]), 5.0);
    }

    #[test]
    fn strip_beat_error_overlays_keep_sources_apart_and_preserve_holes() {
        let trend: Vec<_> = (0..4)
            .map(|i| TrendPoint {
                t: i as f64,
                rate_s_per_day: None,
                amplitude_deg: None,
                amplitude_even_deg: None,
                amplitude_odd_deg: None,
                beat_error_unlock_ms: (i != 1).then_some(0.2),
                beat_error_ms: Some(0.8),
                rate_error_s_per_day: None,
                amplitude_error_deg: None,
                beat_error_unlock_error_ms: None,
                heard: true,
            })
            .collect();
        let overlays = strip_overlays_drawn([false, false, true], &trend, 0.0, 3.0, &theme::DARK);
        assert_eq!(overlays.len(), 2);
        assert_eq!(overlays[0].name, "Beat Error from the Unlock");
        assert_eq!(overlays[1].name, "Beat Error from the Drop");
        assert_eq!(overlays[0].points.len(), 4);
        assert!(overlays[0].points[1][1].is_nan());
        assert_eq!(overlays[1].points[1], [1.0, 0.8]);
        assert!(overlays[1].points[0][1].is_nan());
        assert!(overlays[1].points[2][1].is_nan());
    }

    /// Only the dots in the strip's view count: the 0:00 peak scrolled
    /// off, or dots after the strip's newest edge moved back, don't (Trevor
    /// on #2066).
    #[test]
    fn only_the_dots_in_view_are_counted() {
        let at = |time| timegrapher_core::beats::Beat {
            index: 0,
            time,
            quality: 1.0,
        };
        let dots = [at(0.0), at(12.0), at(14.0), at(30.0)];
        assert_eq!(dots_in_view(&dots, 10.0, 20.0), 2);
        assert_eq!(dots_in_view(&dots, 20.0, 29.0), 0);
        assert_eq!(dots_in_view(&dots, 0.0, 12.0), 2, "both ends in view");
        assert_eq!(dots_in_view(&dots, 25.0, 40.0), 1);
    }

    /// The note says as many faint dots as are in view: none, the one
    /// peak on pure silence, or several (#2053).
    #[test]
    fn the_strip_note_says_the_dots_in_view() {
        let note = |wait, dots| strip_note(true, (wait, dots), false, 10.0);
        let w = Some("Waiting for Beats");
        assert_eq!(note(w, 0).as_deref(), Some("Waiting for Beats."));
        assert_eq!(
            note(w, 1).as_deref(),
            Some("Waiting for Beats. The faint dot is a sound that might be a beat.")
        );
        assert_eq!(
            note(None, 5).as_deref(),
            Some("No regular beat found yet. The faint dots are sounds that might be beats.")
        );
    }
}
