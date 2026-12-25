//! Each station card's live view while Settings › Stations is open
//! (#3247): its level, Heard when its microphone is tapped, and its beat
//! through Reduce USB Whine with the filter's countdown. Core reads it
//! all ([`timegrapher_core::station_scope`]); this says which microphones
//! listen and draws what core read.
//!
//! Only a station's chosen microphone listens, never one no station has
//! chosen (a paired phone, say). A station whose bench listens is fed
//! that bench's sound, its take's own; any other opens its microphone
//! for as long as the page is open, without a take, keeping nothing.
//! Leaving the page, or Find listening, lets every one go.

use super::*;
use crate::away::Away;
use timegrapher_core::station_scope::{self, Scope, Whine};

/// How a card's microphone is opened: on its own thread; in tests, a
/// file standing in for it.
pub(super) type Opener = fn(&str) -> recording::inputs::OpenAway;

fn open_mic(mic: &str) -> recording::inputs::OpenAway {
    recording::inputs::open_away(Some(mic.to_string()), None)
}

/// The cards' live views, by station.
pub(crate) struct CardScopes {
    pub(super) opener: Opener,
    cards: Vec<Option<CardScope>>,
    /// The selected card while Settings › Stations is open (#3258): the
    /// headphones hear its microphone.
    selected: Option<usize>,
}

impl Default for CardScopes {
    fn default() -> Self {
        CardScopes {
            opener: open_mic,
            cards: Vec::new(),
            selected: None,
        }
    }
}

impl CardScopes {
    /// The input station `i`'s card opened itself, while it listens.
    pub(super) fn own(&self, i: usize) -> Option<&Capture> {
        self.cards.get(i)?.as_ref()?.own.as_ref()
    }

    /// A bench's sound, `x` at `rate`, for the card `card` names
    /// ([`TimegrapherApp::scope_card`]), while that card listens.
    pub(super) fn hear(&mut self, card: Option<(usize, bool)>, rate: u32, x: &[f32]) {
        let Some((i, whine_on)) = card else {
            return;
        };
        if let Some(Some(c)) = self.cards.get_mut(i) {
            c.hear(rate, x, whine_on);
        }
    }
}

/// One card's live view: its microphone, what it read, and the input it
/// opened itself, or why that last failed and when.
pub(super) struct CardScope {
    mic: String,
    scope: Option<Scope>,
    own: Option<Capture>,
    opening: Option<recording::inputs::OpenAway>,
    fault: Option<String>,
    failed_at: Option<std::time::Instant>,
}

impl CardScope {
    fn new(mic: String) -> CardScope {
        CardScope {
            mic,
            scope: None,
            own: None,
            opening: None,
            fault: None,
            failed_at: None,
        }
    }

    /// Station `i`'s card failed to listen with `e`: kept to show and to
    /// try again after [`station_scope::RETRY_S`], logged once while the
    /// same error repeats.
    fn failed(&mut self, i: usize, e: String) {
        if self.fault.as_ref() != Some(&e) {
            applog::warn(&format!(
                "Station {}'s card couldn't listen on {}: {e}",
                i + 1,
                self.mic
            ));
        }
        (self.fault, self.failed_at) = (Some(e), Some(std::time::Instant::now()));
    }

    /// Whether to open its microphone now. A failed open is tried again
    /// every [`station_scope::RETRY_S`] while the page is open: what held
    /// the input may have let it go (#3306).
    fn to_open(&self) -> bool {
        let due = |t: std::time::Instant| t.elapsed().as_secs_f64() >= station_scope::RETRY_S;
        self.own.is_none() && self.opening.is_none() && self.failed_at.is_none_or(due)
    }

    /// Take in `x` at `rate`: a scope made afresh at a new rate.
    fn hear(&mut self, rate: u32, x: &[f32], whine_on: bool) {
        if self.scope.as_ref().is_none_or(|s| s.sample_rate() != rate) {
            self.scope = Some(Scope::new(rate, whine_on));
        }
        if let Some(s) = &mut self.scope {
            s.push(x);
        }
    }
}

impl TimegrapherApp {
    /// Each frame: while Settings › Stations is open and Find isn't
    /// listening, every station with a microphone chosen listens for its
    /// card; otherwise none does.
    pub(super) fn follow_scopes(&mut self, ctx: &egui::Context) {
        self.follow_selection();
        let open = self.settings_tab == Some(Tab::Stations) && self.find_listens_why().is_none();
        if !open {
            self.scopes.cards.clear();
            return;
        }
        let n = self.stations.len();
        self.scopes.cards.resize_with(n, || None);
        for i in 0..n {
            self.follow_scope(i);
        }
        if self.scopes.cards.iter().any(Option::is_some) {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// One card selected while Stations is open (#3258): opening it
    /// selects the station whose tab is on show (a take's own tab: the
    /// first); leaving it lets the selection go.
    fn follow_selection(&mut self) {
        let last = self.stations.len().saturating_sub(1);
        self.scopes.selected = match self.settings_tab == Some(Tab::Stations) {
            false => None,
            true => Some(
                (self.scopes.selected)
                    .unwrap_or_else(|| self.shown_station().unwrap_or(0))
                    .min(last),
            ),
        };
    }

    /// The selected station card, while Settings › Stations is open.
    pub(super) fn selected_card(&self) -> Option<usize> {
        self.scopes.selected
    }

    /// Select station `i`'s card.
    pub(super) fn select_card(&mut self, i: usize) {
        self.scopes.selected = Some(i);
    }

    /// Station `i`'s card: fed by its bench while that listens, else its
    /// own microphone opened, its sound taken in.
    fn follow_scope(&mut self, i: usize) {
        self.list_before_opening(i);
        let Some(mic) = self.station_mic(i).map(str::to_string) else {
            self.scopes.cards[i] = None;
            return;
        };
        if self.scopes.cards[i].as_ref().is_some_and(|c| c.mic != mic) {
            self.scopes.cards[i] = None;
        }
        let whine_on = self.card_whine_on(i);
        let by_bench = self.station_listening(i);
        let opener = self.scopes.opener;
        let card = self.scopes.cards[i].get_or_insert_with(|| CardScope::new(mic.clone()));
        if let Some(s) = &mut card.scope {
            s.set_whine(whine_on);
        }
        if by_bench {
            // Its bench's listen is the newer fact (Vernon 370 on #3313).
            (card.own, card.opening, card.fault, card.failed_at) = (None, None, None, None);
            return;
        }
        if card.to_open() {
            card.opening = Some(opener(&mic));
        }
        if let Some(done) = card.opening.as_ref().and_then(Away::answer) {
            card.opening = None;
            match done.and_then(|r| r) {
                Ok(c) => (card.own, card.fault, card.failed_at) = (Some(c), None, None),
                Err(e) => card.failed(i, e),
            }
        }
        let mut heard = Vec::new();
        while let Some(c) = &card.own {
            match c.rx.try_recv() {
                Ok(capture::Event::Audio(b)) => heard.push((c.sample_rate, b.samples)),
                Ok(capture::Event::Error(e)) => {
                    card.own = None;
                    card.failed(i, e);
                }
                Ok(capture::Event::End) | Err(TryRecvError::Disconnected) => card.own = None,
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
            }
        }
        let meter = self.idle_levels.entry(Some(mic)).or_default();
        for (rate, x) in &heard {
            meter.hear(x);
            card.hear(*rate, x, whine_on);
        }
        // What the headphones hear of it follows its Reduce USB Whine
        // switch, as a bench's does (Hugh 198 on #3271).
        if let Some(c) = &card.own {
            c.set_usb_whine(whine_on);
            c.set_usb_whine_ratio(card.scope.as_ref().and_then(Scope::whine_ratio));
        }
    }

    /// Before station `i`'s card opens its microphone: the inputs listed
    /// if its card's name may be another's now, so it opens the right one
    /// or says it can't tell (#4116). Else they aren't, as listing opens
    /// each for a moment.
    fn list_before_opening(&mut self, i: usize) {
        let card = self.scopes.cards[i].as_ref();
        if self.station_listening(i) || !card.is_none_or(CardScope::to_open) {
            return;
        }
        let p = &self.stands.pairing;
        let doubt = |m| p.mic_moved(m) || p.mic_by_name(m);
        if self.station_mic(i).is_some_and(doubt) {
            self.ensure_devices();
        }
    }

    /// The card the bench on show's sound goes to, and whether its Reduce
    /// USB Whine is on: none on a take's own tab.
    pub(super) fn scope_card(&self) -> Option<(usize, bool)> {
        let i = self.bench.station;
        (!self.bench.take_only).then(|| (i, self.card_whine_on(i)))
    }

    /// The input station `i`'s Reduce USB Whine is kept for: the bench
    /// on show's own key for its station, else the station's microphone.
    pub(super) fn card_whine_key(&self, i: usize) -> Option<String> {
        match Some(i) == self.shown_station() {
            true => Some(self.whine_key()),
            false => self.station_mic(i).map(str::to_string),
        }
    }

    fn card_whine_on(&self, i: usize) -> bool {
        self.card_whine_key(i)
            .is_some_and(|k| self.usb_whine_on.contains(&k))
    }

    /// Station `i`'s card listening on a microphone it opened itself.
    pub(super) fn scope_listening(&self, i: usize) -> bool {
        self.card_scope(i).is_some_and(|c| c.own.is_some())
    }

    /// Why station `i`'s own microphone didn't open for its card.
    pub(super) fn scope_fault(&self, i: usize) -> Option<&str> {
        self.card_scope(i)?.fault.as_deref()
    }

    fn card_scope(&self, i: usize) -> Option<&CardScope> {
        self.scopes.cards.get(i)?.as_ref()
    }

    fn scope_of(&self, i: usize) -> Option<&Scope> {
        self.card_scope(i)?.scope.as_ref()
    }

    /// Whether station `i`'s microphone was just tapped.
    pub(super) fn card_heard(&self, i: usize) -> bool {
        self.scope_of(i).is_some_and(Scope::heard)
    }

    /// Station `i`'s beat, live, `w` wide, under its Reduce USB Whine:
    /// the Tick profile in dB with its Unlock marked and, under it, the
    /// filter's state line, or a dashed box saying what to do while no beat
    /// is found, as tall as the beat and its line so the card holds still
    /// as a beat comes and goes (#3455). Nothing for a station with no
    /// microphone (Hugh 197).
    pub(super) fn beat_view(&self, ui: &mut egui::Ui, i: usize, w: f32) {
        if self.station_mic(i).is_none() {
            return;
        }
        let pal = theme::pal(ui);
        let h = beat_h(w);
        let scope = self.scope_of(i);
        let Some(beat) = scope.and_then(Scope::tick_db) else {
            let all = h + ui.spacing().item_spacing.y + whine_line_h(ui);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, all), egui::Sense::hover());
            ui.painter().rect_filled(rect, 6.0, pal.card);
            super::station_card::dashed_outline(ui.painter(), rect, pal.text_tertiary);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                NO_BEAT,
                egui::FontId::proportional(theme::CAPTION_PT),
                pal.text_secondary,
            );
            return;
        };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
        draw_beat(ui, rect, &beat);
        let (w, left) = scope.map_or((Whine::Off, 0.0), Scope::whine);
        whine_line(ui, w, left, beat.unlock_at_ms.is_some());
    }
}

/// The beat view's height against its width. In the app's least window,
/// 800 pt, a card is only under [`super::station_card::CARD_W`] when it
/// has the whole width, so the view is never under the 96 pt Hugh 197's
/// spec on #3247 asks (Vernon 341 measured 176 pt at 800).
const BEAT_ASPECT: f32 = 0.25;

/// The beat view's height on a card `w` wide.
pub(super) fn beat_h(w: f32) -> f32 {
    w * BEAT_ASPECT
}

/// `beat` across `rect` on a control's grey, the line in the secondary
/// text colour, with its Unlock as the Tick Tock Profile marks it: a thin
/// line in the unlock's colour, named at its top.
fn draw_beat(ui: &egui::Ui, rect: egui::Rect, beat: &station_scope::BeatDb) {
    let pal = theme::pal(ui);
    let p = ui.painter();
    p.rect_filled(rect, 6.0, pal.control);
    let inner = rect.shrink2(Vec2::new(6.0, 6.0));
    let span = (beat.step_ms * beat.db.len().saturating_sub(1) as f64) as f32;
    let x = |ms: f64| inner.left() + inner.width() * ms as f32 / span;
    let floor = station_scope::FLOOR_DB;
    if let Some(u) = beat.unlock_at_ms {
        let top = egui::pos2(x(u), inner.top());
        p.line_segment(
            [top, egui::pos2(x(u), inner.bottom())],
            egui::Stroke::new(1.0_f32, pal.unlock),
        );
        p.text(
            top + Vec2::new(4.0, 0.0),
            egui::Align2::LEFT_TOP,
            UNLOCK,
            theme::semibold(11.5),
            pal.unlock,
        );
    }
    let line: Vec<egui::Pos2> = (beat.db.iter().enumerate())
        .map(|(k, v)| {
            egui::pos2(
                x(beat.step_ms * k as f64),
                inner.bottom() - inner.height() * (v - floor) / -floor,
            )
        })
        .collect();
    p.add(egui::Shape::line(
        line,
        egui::Stroke::new(1.2_f32, pal.text_secondary),
    ));
}

/// The room [`whine_line`] keeps: two lines.
fn whine_line_h(ui: &egui::Ui) -> f32 {
    let font = egui::FontId::proportional(theme::CAPTION_PT);
    2.0 * ui.fonts_mut(|f| f.row_height(&font))
}

/// The line under the beat, in core's words, room kept for two lines so
/// the card holds still as they change: while the filter looks, led by a
/// ring filling as its first block passes.
fn whine_line(ui: &mut egui::Ui, w: Whine, left: f64, unlock: bool) {
    let pal = theme::pal(ui);
    let font = egui::FontId::proportional(theme::CAPTION_PT);
    let row = ui.fonts_mut(|f| f.row_height(&font));
    let ring = matches!(w, Whine::Finding(_));
    let ring_w = if ring { CHIP_RING + 6.0 } else { 0.0 };
    let width = ui.available_width();
    let words = station_scope::whine_words(w, unlock);
    let text = ui.fonts_mut(|f| f.layout(words, font, pal.text_secondary, width - ring_w));
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(width, whine_line_h(ui)), egui::Sense::hover());
    let p = ui.painter();
    if ring {
        let c = egui::pos2(rect.left() + CHIP_RING / 2.0, rect.top() + row / 2.0);
        let r = CHIP_RING / 2.0 - 1.5;
        p.circle_stroke(c, r, egui::Stroke::new(3.0_f32, pal.control));
        let done = station_scope::whine_done(left);
        let arc: Vec<egui::Pos2> = (0..=32)
            .map(|k| {
                let a =
                    -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * done * k as f32 / 32.0;
                c + r * Vec2::angled(a)
            })
            .collect();
        p.add(egui::Shape::line(
            arc,
            egui::Stroke::new(3.0_f32, pal.accent),
        ));
    }
    p.galley(
        rect.left_top() + Vec2::new(ring_w, 0.0),
        text,
        pal.text_secondary,
    );
}

const CHIP_RING: f32 = 14.0;

/// The unlock's mark, named as the Tick Tock Profile names it.
pub(super) const UNLOCK: &str = "Unlock";
/// In the beat view's place while no beat is found.
pub(super) const NO_BEAT: &str = "Put a ticking watch on this microphone to see its beat.";

#[cfg(test)]
#[path = "card_scope_tests.rs"]
mod tests;
