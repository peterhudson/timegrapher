//! The Rate card's chip on the microphone's own clock (#3916): that Quartz
//! Correction is being measured while no correction is known for it, and
//! Keep once it is. The timing, the figures and Keep are Quartz
//! Correction's own ([`TimegrapherApp::clock_timing`],
//! [`TimegrapherApp::keep_clock`]).
use super::readouts::limits_chip_words;
use super::*;
use std::cell::Cell;
use timegrapher_core::figure_text::figure;
use timegrapher_core::library::base_digits as base;

/// What the chip says of the microphone's clock.
pub(super) struct ClockNote {
    state: State,
    /// Keep was pressed in its popup.
    pub(super) keep: Cell<bool>,
}

enum State {
    /// Being timed: seconds heard of the seconds needed, and why the USB
    /// lines read are not used, where they aren't.
    Measuring {
        heard_s: f64,
        needed_s: f64,
        lines: Option<String>,
    },
    /// Timed, and offered to keep: what it is and does to a rate.
    Ready(String),
}

const MEASURING: &str = "Measuring Quartz Correction";
const READY: &str = "Quartz Correction Ready";

/// A card's chip: its limits, each in short and as a sentence, and on the
/// Rate card the clock's note.
#[derive(Clone, Copy)]
pub(super) struct CardChip<'a> {
    pub(super) limits: &'a [(String, String)],
    pub(super) clock: Option<&'a ClockNote>,
}

impl ClockNote {
    pub(super) fn ready(&self) -> bool {
        matches!(self.state, State::Ready(_))
    }

    fn title(&self) -> &'static str {
        match self.state {
            State::Measuring { .. } => MEASURING,
            State::Ready(_) => READY,
        }
    }

    /// The chip's shorter words: the share heard, never all of it while
    /// the clock isn't known, or what the click offers.
    fn short(&self) -> String {
        match &self.state {
            State::Measuring {
                heard_s, needed_s, ..
            } if heard_s < needed_s => {
                format!("{:.0}%", (heard_s / needed_s * 100.0).floor())
            }
            State::Measuring { .. } => "99%".into(),
            State::Ready(_) => "Keep".into(),
        }
    }

    /// The popup's words under its title; with `open`, clicked open and
    /// not only hovered, Keep can be pressed.
    fn body(&self, ui: &mut egui::Ui, open: bool) {
        match &self.state {
            State::Measuring {
                heard_s,
                needed_s,
                lines,
            } => {
                theme::chip_sentence(
                    ui,
                    "The app is timing this microphone's clock against the computer's. Until \
                     that is done, every rate includes the microphone's own clock error, \
                     usually 1 to 4 s/d and sometimes more.",
                );
                if let Some(l) = lines {
                    theme::chip_sentence(ui, l);
                }
                let min = |s: f64| (s / 60.0).floor();
                theme::chip_sentence(
                    ui,
                    &format!(
                        "Keep listening for {:.0} minutes in one go, with or without a watch. \
                         Then you can apply the correction here.",
                        min(*needed_s)
                    ),
                );
                let frac = (heard_s / needed_s) as f32;
                ui.scope(|ui| {
                    // The bar's empty part, seen on the popup's own ground.
                    ui.visuals_mut().extreme_bg_color = theme::pal(ui).control_active;
                    ui.add(egui::ProgressBar::new(frac).desired_height(6.0));
                });
                let heard = if heard_s < needed_s {
                    format!(
                        "{:.0} min of {:.0} min heard",
                        min(*heard_s),
                        min(*needed_s)
                    )
                } else {
                    format!(
                        "{:.0} min heard. A steadier measurement needs a little longer.",
                        min(*heard_s)
                    )
                };
                ui.label(
                    RichText::new(heard)
                        .size(12.0)
                        .color(theme::pal(ui).text_secondary),
                );
            }
            State::Ready(words) => {
                theme::chip_sentence(ui, words);
                if open {
                    let keep = ui.horizontal(|ui| ui.add(theme::primary(ui, "Keep")));
                    if keep.inner.clicked() {
                        self.keep.set(true);
                        ui.close();
                    }
                }
                theme::chip_sentence(
                    ui,
                    "Right only if the computer's clock is kept by internet time.",
                );
            }
        }
    }
}

impl CardChip<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.limits.is_empty() && self.clock.is_none()
    }

    /// The chip's words, the first form that `fits`. The clock's come
    /// first alone or when ready to keep, else after the limits, counted
    /// with them. On the `trend` row, a clock being timed is a bare chip,
    /// and one ready is always Keep.
    pub(super) fn words(&self, trend: bool, fits: impl Fn(&str) -> bool) -> String {
        let Some(c) = self.clock else {
            return limits_chip_words(self.limits, fits);
        };
        if !c.ready() && !self.limits.is_empty() {
            let mut all = self.limits.to_vec();
            all.push((c.title().into(), String::new()));
            return limits_chip_words(&all, fits);
        }
        match (trend, c.ready()) {
            (true, true) => return c.short(),
            (true, false) => return String::new(),
            _ => {}
        }
        let full = match self.limits.len() {
            0 => c.title().to_string(),
            n => format!("{} +{n}", c.title()),
        };
        [full, c.short()]
            .into_iter()
            .find(|w| fits(w))
            .unwrap_or_default()
    }

    /// Draw the chip saying `words` on the card `caption`, no wider than
    /// `max_w`.
    pub(super) fn draw(&self, ui: &mut egui::Ui, words: &str, caption: &str, max_w: f32) {
        let ready = self.clock.filter(|c| c.ready());
        let timing = self.clock.filter(|c| !c.ready());
        theme::chip_of(ui, words, ready.is_some(), max_w, |ui, open| {
            if let Some(c) = ready {
                theme::chip_title(ui, c.title());
                c.body(ui, open);
            }
            if !self.limits.is_empty() {
                theme::chip_title(ui, caption);
                for l in self.limits {
                    theme::chip_sentence(ui, &l.1);
                }
            }
            if let Some(c) = timing {
                theme::chip_title(ui, c.title());
                c.body(ui, open);
            }
        });
    }
}

impl TimegrapherApp {
    /// The Rate card's note on the microphone's clock: while listening on
    /// one with no correction kept, once its sound was read for USB lines
    /// and they correct nothing. None stopped or on a take opened, where
    /// nothing is being timed.
    pub(super) fn clock_note(&self) -> Option<ClockNote> {
        let rec = &self.bench.recording;
        if rec.clock.is_some() {
            return None;
        }
        let usb = rec.live_usb.as_ref()?.clock();
        if usb.usb_ppm().is_some() || usb.not_yet(false).is_some() {
            return None;
        }
        let t = self.clock_timing()?;
        let state = match self.clock_offer() {
            Some(f) => State::Ready(ready_words(f)),
            None => State::Measuring {
                heard_s: t.heard_s,
                needed_s: t.needed_s,
                lines: usb.read_note(None),
            },
        };
        Some(ClockNote {
            state,
            keep: Cell::new(false),
        })
    }
}

/// What the clock timed, `f`, is and does to a rate, and what Keep does.
fn ready_words(f: &timegrapher_core::clock::ClockFit) -> String {
    use timegrapher_core::figure_text::is_zero_text;
    let ppm = timegrapher_core::clock::ppm_words(f.ppm, Some(f.ppm_sd));
    let off = figure(f.rate_error_s_per_day.abs(), None, base::RATE, false);
    if is_zero_text(&off) {
        return format!(
            "This microphone's clock runs {ppm}, too little to change a rate. Keep saves it, \
             and this note won't show again for this microphone."
        );
    }
    let way = match f.rate_error_s_per_day < 0.0 {
        true => "low",
        false => "high",
    };
    format!(
        "This microphone's clock runs {ppm}, so every rate reads {off} s/d {way}. Keep \
         corrects them, now and each time you listen on it."
    )
}

#[cfg(test)]
#[path = "clock_note_tests.rs"]
mod tests;
