//! A station's Stand row in Settings › Stations (#3030, S5): pick the
//! station's motorised stand from a menu and Wiggle it to see which it
//! is; Look for Stands, beside Add Station, finds the stands. Core finds
//! the stands and moves them ([`timegrapher_core::stand::pairing`]); both
//! take a moment, so each runs on a thread of its own and the page shows
//! it running.
//!
//! No port is opened and nothing moves on its own: a look is only ever a
//! press of Look for Stands, and a Wiggle a press of Wiggle. Until a look,
//! the page only lists the ports, to say whether the stands the stations
//! keep are connected. One stand moves at a time, and a station listening
//! isn't wiggled.

use super::stand_find::Finds;
use super::stand_setup::StandSetup;
use super::*;
use std::sync::mpsc::{self, Receiver};
use timegrapher_core::stand::pairing::{self, Found, FoundStand, StandId, WiggleFault};

/// The stands found, and the look or wiggle running.
pub(crate) struct Stands {
    /// Which kept stands are connected, by listing the ports:
    /// [`pairing::connected`], another in tests.
    pub(super) lister: fn(&[StandId]) -> Vec<FoundStand>,
    /// What the last look found; `None` before the first.
    pub(super) found: Option<Found>,
    /// Before any look, the stands the stations keep whose controller is
    /// plugged in, by listing the ports; `None` until listed.
    pub(super) connected: Option<Vec<FoundStand>>,
    /// A look running.
    pub(super) finding: Option<Receiver<Found>>,
    /// The stand wiggling, and its answer to come.
    pub(super) wiggling: Option<(StandId, Receiver<Result<(), WiggleFault>>)>,
    /// The stand whose last wiggle failed, and why.
    fault: Option<(StandId, WiggleFault)>,
    /// The Set Up sheet open, if one is: it holds its stand's controller.
    pub(super) setup: Option<StandSetup>,
    /// Find Each Stand's Microphone: running, or what it last said.
    pub(super) find: Finds,
    /// The station whose stand the person said doesn't match its
    /// drawing: Set Up opens on it at Match once it stops listening.
    pub(super) set_up_again: Option<usize>,
}

impl Default for Stands {
    fn default() -> Stands {
        Stands {
            lister: pairing::connected,
            found: None,
            connected: None,
            finding: None,
            wiggling: None,
            fault: None,
            setup: None,
            find: Finds::default(),
            set_up_again: None,
        }
    }
}

/// The width of the Stand menu.
const STAND_MENU_W: f32 = 200.0;

const STAND_HINT: &str =
    "The motorised stand this station's watch sits on, if it has one. A stand another station \
     has is greyed out.";

const WIGGLE_HINT: &str = "Turn this stand a few degrees and back, to see which one it is";
/// Why a stand isn't moved while its station listens: said under the row
/// and on the greyed buttons.
pub(super) const LISTENING: &str =
    "Stop Listen first: a stand doesn't move while its station listens";

/// Set Up's hint; `zero` is 6D as the user names positions.
fn set_up_hint(zero: &str) -> String {
    format!("Tell the app which servo does what and where {zero} is, step by step")
}

const LOOK_HINT: &str = "Look for motorised stands, after plugging a stand's controller in.";

/// Why a wiggle, Set Up or a look waits while the Current Position card's
/// stand turns the watch: its port opens for one at a time (Hugh 195 on
/// #3237).
const CARD_TURNING: &str = "Wait for the stand to stop turning the watch";

impl TimegrapherApp {
    /// Look for stands, unless a look is running or a stand is wiggling:
    /// a look opens every controller, and a port opens for one at a time.
    pub(super) fn look_for_stands(&mut self) {
        if self.look_refused().is_some() {
            return;
        }
        // A look may name the stands afresh: Find's lines go with it.
        self.stands.find.said.clear();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(pairing::find());
        });
        self.stands.finding = Some(rx);
    }

    /// Take in a look or wiggle that has finished; keep drawing while one
    /// runs. The first time, list which kept stands are connected: that
    /// opens no port.
    pub(super) fn poll_stands(&mut self, ctx: &egui::Context) {
        if self.stands.connected.is_none() {
            let kept: Vec<StandId> = (self.stations.iter())
                .filter_map(|s| s.stand.clone())
                .collect();
            self.stands.connected = Some(match kept.is_empty() {
                true => Vec::new(),
                false => (self.stands.lister)(&kept),
            });
        }
        if let Some(rx) = &self.stands.finding {
            match rx.try_recv() {
                Ok(found) => self.stands_found(found),
                Err(TryRecvError::Disconnected) => self.stands_found(Found::default()),
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
        if let Some((id, rx)) = &self.stands.wiggling {
            let answer = match rx.try_recv() {
                Ok(a) => Some(a),
                Err(TryRecvError::Disconnected) => Some(Err(WiggleFault {
                    words: "the wiggle stopped",
                    detail: "The wiggle's thread ended without an answer".into(),
                })),
                Err(TryRecvError::Empty) => None,
            };
            match answer {
                Some(a) => {
                    let id = id.clone();
                    self.wiggled(id, a);
                }
                None => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
    }

    /// A look found `found`.
    pub(super) fn stands_found(&mut self, found: Found) {
        for note in found.notes.iter().chain(&found.faults) {
            applog::info(&format!("stands: {note}"));
        }
        self.stands.found = Some(found);
        self.stands.finding = None;
    }

    /// Stand `id`'s wiggle ended with `answer`.
    fn wiggled(&mut self, id: StandId, answer: Result<(), WiggleFault>) {
        self.stands.wiggling = None;
        self.stands.fault = match answer {
            Ok(()) => None,
            Err(e) => {
                applog::info(&format!("stand wiggle failed: {}", e.detail));
                Some((id, e))
            }
        };
    }

    /// Wiggle station `i`'s stand, unless [`Self::wiggle_refused`].
    pub(super) fn wiggle_stand(&mut self, i: usize) {
        if self.wiggle_refused(i).is_some() {
            return;
        }
        let Some(id) = self.stations[i].stand.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let which = id.clone();
        std::thread::spawn(move || {
            let _ = tx.send(pairing::wiggle(&which));
        });
        self.stands.fault = None;
        self.stands.wiggling = Some((id, rx));
    }

    /// The stand `id`, if it is connected: as the last look found it, or
    /// before any look, as the ports listed say.
    fn found_stand(&self, id: &StandId) -> Option<&FoundStand> {
        let stands = match (&self.stands.found, &self.stands.connected) {
            (Some(f), _) => &f.stands,
            (None, Some(c)) => c,
            (None, None) => return None,
        };
        stands.iter().find(|s| s.id == *id)
    }

    /// Whether the page knows which stands are connected: after a look,
    /// or once the ports are listed.
    fn stands_known(&self) -> bool {
        self.stands.found.is_some() || self.stands.connected.is_some()
    }

    /// The station, other than `except`, that has stand `id`: its name as
    /// shown. One stand serves one station.
    pub(super) fn stand_held_by(&self, id: &StandId, except: usize) -> Option<String> {
        (0..self.stations.len())
            .find(|&j| j != except && self.stations[j].stand.as_ref() == Some(id))
            .map(|j| self.station_title(j))
    }

    /// Whether station `i` is listening, so its stand isn't moved (#3030,
    /// Pairing): its bench is, shown or not (#1862).
    pub(super) fn station_listening(&self, i: usize) -> bool {
        self.bench_of_station(i).is_some_and(bench::Bench::running)
    }

    /// Why station `i`'s stand can't be wiggled now, if it can't: one
    /// stand moves at a time, and a station listening isn't moved (#3030).
    pub(super) fn wiggle_refused(&self, i: usize) -> Option<&'static str> {
        let found =
            (self.stations[i].stand.as_ref()).is_some_and(|id| self.found_stand(id).is_some());
        if !found {
            Some("Pick a stand that is connected")
        } else if self.station_listening(i) {
            Some(LISTENING)
        } else if self.card_turning() {
            Some(CARD_TURNING)
        } else if self.stands.wiggling.is_some() {
            Some("Wait for the other stand to stop")
        } else if self.stands.setup.is_some() {
            Some("Wait for Set Up to close")
        } else if self.stands.finding.is_some() {
            // A look opens every controller, and a port opens for one at a
            // time (Vernon 239).
            Some("Wait for Look for Stands to finish")
        } else if self.stands.find.running() {
            Some("Wait for Find Each Stand's Microphone to finish")
        } else {
            None
        }
    }

    /// How station `i`'s Stand menu names its stand.
    fn stand_label(&self, i: usize) -> String {
        let Some(id) = &self.stations[i].stand else {
            return "No Stand".into();
        };
        match self.found_stand(id) {
            Some(s) => s.name.clone(),
            None if self.stands_known() => "Kept Stand (not connected)".into(),
            None => "Kept Stand".into(),
        }
    }

    /// The words under station `i`'s Stand row, and whether they warn.
    fn stand_caption(&self, i: usize) -> (String, bool) {
        let Some(id) = &self.stations[i].stand else {
            return ("A motorised stand, if the watch sits on one.".into(), false);
        };
        if let Some((f, e)) = &self.stands.fault {
            if f == id {
                let words = e.words.trim_end_matches('.');
                return (format!("Couldn't wiggle: {words}."), true);
            }
        }
        if self.stands.wiggling.as_ref().is_some_and(|(w, _)| w == id) {
            return ("Wiggling…".into(), false);
        }
        if self.stands.finding.is_some() {
            return ("Looking for stands…".into(), false);
        }
        let set_up = match self.found_stand(id) {
            Some(s) if !s.set_up => "Not set up yet.",
            Some(_) => "Set up.",
            None => return (format!("Not connected: {}.", id.detail()), true),
        };
        // While the station listens, Wiggle and Set Up… are greyed: why is
        // said here, not only on a hover (#3216).
        match self.station_listening(i) {
            true => (format!("{set_up} {LISTENING}."), false),
            false => (set_up.into(), false),
        }
    }

    /// Whether the stations show their Stand rows: once a stand is found
    /// or a station keeps one. Without, the page is as it was before
    /// stands, with Look for Stands beside Add Station.
    pub(super) fn stands_shown(&self) -> bool {
        self.stations.iter().any(|s| s.stand.is_some())
            || self
                .stands
                .found
                .as_ref()
                .is_some_and(|f| !f.stands.is_empty())
    }

    /// Why Look for Stands can't start a look now, if it can't: one look
    /// at a time, and none while a stand moves (its port is open).
    pub(super) fn look_refused(&self) -> Option<&'static str> {
        if self.stands.finding.is_some() {
            Some("Looking for stands now")
        } else if self.card_turning() {
            Some(CARD_TURNING)
        } else if self.stands.wiggling.is_some() {
            Some("Wait for the stand to stop")
        } else if self.stands.setup.is_some() {
            Some("Wait for Set Up to close")
        } else if self.stands.find.running() {
            Some("Wait for Find Each Stand's Microphone to finish")
        } else {
            None
        }
    }

    /// Look for Stands, beside Add Station: the one place a look starts.
    pub(super) fn look_for_stands_button(&mut self, ui: &mut egui::Ui) {
        let finding = self.stands.finding.is_some();
        let words = match finding {
            true => "Looking for Stands…",
            false => "Look for Stands",
        };
        let refused = self.look_refused();
        if ui
            .add_enabled(refused.is_none(), theme::secondary(ui, words))
            .on_hover_text(LOOK_HINT)
            .on_disabled_hover_text(refused.unwrap_or(LOOK_HINT))
            .clicked()
        {
            self.look_for_stands();
        }
    }

    /// What the last look found, in lines under Add Station and Look for
    /// Stands: "No stand found." when it found none, then why for each
    /// controller that gave none. Nothing before a look, or while one runs.
    pub(super) fn look_said(&self) -> Vec<String> {
        let Some(found) = self
            .stands
            .found
            .as_ref()
            .filter(|_| self.stands.finding.is_none())
        else {
            return Vec::new();
        };
        let none = found
            .stands
            .is_empty()
            .then(|| "No stand found.".to_string());
        none.into_iter()
            .chain(found.notes.iter().cloned())
            .collect()
    }

    /// The lines of [`Self::look_said`], then [`Self::find_said`], as a
    /// caption.
    pub(super) fn look_caption(&self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        for line in self.look_said().into_iter().chain(self.find_said()) {
            let text = egui::RichText::new(line).size(11.5).color(p.text_secondary);
            ui.add(egui::Label::new(text).wrap());
        }
    }

    /// Station `i`'s Stand row: the menu and Wiggle.
    pub(super) fn stand_row(&mut self, g: &mut theme::Group<'_>, i: usize) {
        let (caption, warn) = self.stand_caption(i);
        let caption = match warn {
            true => theme::Caption::Alert(theme::Alert::Warning, &caption),
            false => theme::Caption::Text(&caption),
        };
        let choices: Vec<(FoundStand, Option<String>)> = (self.stands.found.iter())
            .flat_map(|f| f.stands.iter())
            .map(|s| (s.clone(), self.stand_held_by(&s.id, i)))
            .collect();
        let label = self.stand_label(i);
        let mut pick = self.stations[i].stand.clone();
        let (movable, wiggle_off) = match self.wiggle_refused(i) {
            Some(why) => (false, why),
            None => (true, ""),
        };
        // Why the last wiggle failed, whole, where its caption is short.
        let wiggle_hint = match (&self.stands.fault, &self.stations[i].stand) {
            (Some((f, e)), Some(id)) if f == id => e.detail.clone(),
            _ => WIGGLE_HINT.into(),
        };
        let set_up_off = self.set_up_refused(i);
        let names = self.position_names;
        let (mut wiggle, mut set_up) = (false, None);
        g.row_under("Stand", caption, STAND_HINT, |ui| {
            ui.horizontal(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                egui::ComboBox::from_id_salt(("stand", i))
                    .selected_text(&label)
                    .width(STAND_MENU_W)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut pick, None, "No Stand");
                        for (s, held) in &choices {
                            let r = ui.add_enabled_ui(held.is_none(), |ui| {
                                ui.selectable_value(&mut pick, Some(s.id.clone()), &s.name)
                            });
                            match held {
                                Some(by) => r
                                    .inner
                                    .on_disabled_hover_text(format!("{by} has this stand")),
                                None => r.inner.on_hover_text(&s.detail),
                            };
                        }
                    })
                    .response
                    .on_hover_text(STAND_HINT);
                wiggle = ui
                    .add_enabled(movable, egui::Button::new("Wiggle"))
                    .on_hover_text(wiggle_hint)
                    .on_disabled_hover_text(wiggle_off)
                    .clicked();
                let hint = set_up_hint(&timegrapher_core::stand::setup::rest_name(names));
                if ui
                    .add_enabled(set_up_off.is_none(), egui::Button::new("Set Up…"))
                    .on_hover_text(&hint)
                    .on_disabled_hover_text(set_up_off.unwrap_or(&hint))
                    .clicked()
                {
                    set_up = Some(ui.ctx().clone());
                }
            });
        });
        if pick != self.stations[i].stand {
            applog::info(&format!(
                "{}: stand {}",
                self.station_title(i),
                pick.as_ref().map_or("none".into(), |id| id.detail())
            ));
            self.stations[i].stand = pick;
            // Find's lines may no longer be true.
            self.stands.find.said.clear();
        }
        if wiggle {
            self.wiggle_stand(i);
        }
        if let Some(ctx) = set_up {
            self.set_up_stand(&ctx, i);
        }
    }
}

#[cfg(test)]
#[path = "stand_row_tests.rs"]
pub(super) mod tests;
