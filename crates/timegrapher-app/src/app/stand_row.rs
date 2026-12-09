//! A station's Stand row in Settings › Stations (#3030, S5): pick the
//! station's motorised stand from a menu, Wiggle it to see which it is,
//! and Rescan after plugging a controller in. Core finds the stands and
//! moves them ([`timegrapher_core::stand::pairing`]); both take a moment,
//! so each runs on a thread of its own and the row shows it running.
//!
//! One stand moves at a time, and nothing moves on its own: a Wiggle is
//! only ever the user's press. A station listening isn't wiggled.

use super::*;
use std::sync::mpsc::{self, Receiver};
use timegrapher_core::stand::pairing::{self, Found, FoundStand, StandId};

/// The stands found, and the look or wiggle running.
#[derive(Default)]
pub(crate) struct Stands {
    /// What the last look found; `None` before the first.
    found: Option<Found>,
    /// A look running.
    finding: Option<Receiver<Found>>,
    /// The stand wiggling, and its answer to come.
    wiggling: Option<(StandId, Receiver<Result<(), String>>)>,
    /// The stand whose last wiggle failed, and why.
    fault: Option<(StandId, String)>,
}

/// The width of the Stand menu.
const STAND_MENU_W: f32 = 200.0;

const STAND_HINT: &str =
    "The motorised stand this station's watch sits on, if it has one. A stand another station \
     has is greyed out.";

const WIGGLE_HINT: &str = "Turn this stand a few degrees and back, to see which one it is";

const LOOK_HINT: &str =
    "Look for motorised stands, after plugging a stand's controller in. A station's Stand row \
     shows once one is found.";

const RESCAN_HINT: &str = "Look for stands again, after plugging a controller in";

impl TimegrapherApp {
    /// Look for stands, unless a look is running.
    pub(super) fn look_for_stands(&mut self) {
        if self.stands.finding.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(pairing::find());
        });
        self.stands.finding = Some(rx);
    }

    /// Take in a look or wiggle that has finished; keep drawing while one
    /// runs.
    pub(super) fn poll_stands(&mut self, ctx: &egui::Context) {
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
                Err(TryRecvError::Disconnected) => Some(Err("the wiggle stopped".into())),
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
        for note in &found.notes {
            applog::info(&format!("stands: {note}"));
        }
        self.stands.found = Some(found);
        self.stands.finding = None;
    }

    /// Stand `id`'s wiggle ended with `answer`.
    fn wiggled(&mut self, id: StandId, answer: Result<(), String>) {
        self.stands.wiggling = None;
        self.stands.fault = match answer {
            Ok(()) => None,
            Err(e) => {
                applog::info(&format!("stand wiggle failed: {e}"));
                Some((id, format!("Couldn't wiggle: {e}.")))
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

    /// The stand found as `id`, if the last look found it.
    fn found_stand(&self, id: &StandId) -> Option<&FoundStand> {
        self.stands
            .found
            .as_ref()?
            .stands
            .iter()
            .find(|s| s.id == *id)
    }

    /// The station, other than `except`, that has stand `id`: its name as
    /// shown. One stand serves one station.
    pub(super) fn stand_held_by(&self, id: &StandId, except: usize) -> Option<String> {
        (0..self.stations.len())
            .find(|&j| j != except && self.stations[j].stand.as_ref() == Some(id))
            .map(|j| self.station_title(j))
    }

    /// Whether station `i` is listening, so its stand isn't moved (#3030,
    /// Pairing). Only the bench's station listens until several benches do.
    fn station_listening(&self, i: usize) -> bool {
        i == self.bench.station && self.running()
    }

    /// Why station `i`'s stand can't be wiggled now, if it can't: one
    /// stand moves at a time, and a station listening isn't moved (#3030).
    pub(super) fn wiggle_refused(&self, i: usize) -> Option<&'static str> {
        let found =
            (self.stations[i].stand.as_ref()).is_some_and(|id| self.found_stand(id).is_some());
        if !found {
            Some("Pick a stand that is connected")
        } else if self.station_listening(i) {
            Some("Not while this station listens")
        } else if self.stands.wiggling.is_some() {
            Some("Wait for the other stand to stop")
        } else {
            None
        }
    }

    /// How station `i`'s Stand menu names its stand.
    fn stand_label(&self, i: usize) -> String {
        match (&self.stations[i].stand, &self.stands.found) {
            (None, _) => "No Stand".into(),
            (Some(id), _) if self.found_stand(id).is_some() => self
                .found_stand(id)
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            (Some(_), None) => "The Stand Kept".into(),
            (Some(_), Some(_)) => "The Stand Kept (not connected)".into(),
        }
    }

    /// The words under station `i`'s Stand row, and whether they warn.
    fn stand_caption(&self, i: usize) -> (String, bool) {
        let Some(id) = &self.stations[i].stand else {
            return ("A motorised stand, if the watch sits on one.".into(), false);
        };
        if let Some((f, e)) = &self.stands.fault {
            if f == id {
                return (e.clone(), true);
            }
        }
        if self.stands.wiggling.as_ref().is_some_and(|(w, _)| w == id) {
            return ("Wiggling…".into(), false);
        }
        if self.stands.finding.is_some() {
            return ("Looking for stands…".into(), false);
        }
        match self.found_stand(id) {
            Some(s) if !s.set_up => ("Not set up yet.".into(), false),
            Some(_) => ("Set up.".into(), false),
            None => (format!("Not found: {}.", id.detail()), true),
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

    /// Look for Stands, beside Add Station while no Stand row shows. The
    /// first time the page is drawn it looks by itself (nothing moves).
    pub(super) fn look_for_stands_button(&mut self, ui: &mut egui::Ui) {
        if self.stands.found.is_none() {
            self.look_for_stands();
        }
        if self.stands_shown() {
            return;
        }
        let finding = self.stands.finding.is_some();
        let words = match finding {
            true => "Looking for Stands…",
            false => "Look for Stands",
        };
        if ui
            .add_enabled(!finding, theme::secondary(ui, words))
            .on_hover_text(LOOK_HINT)
            .clicked()
        {
            self.look_for_stands();
        }
    }

    /// Station `i`'s Stand row: the menu, Wiggle and Rescan.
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
        let notes = (self.stands.found.as_ref()).map_or_else(Vec::new, |f| f.notes.clone());
        let label = self.stand_label(i);
        let mut pick = self.stations[i].stand.clone();
        let (movable, wiggle_off) = match self.wiggle_refused(i) {
            Some(why) => (false, why),
            None => (true, ""),
        };
        let mut wiggle = false;
        let mut rescan = false;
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
                        for n in &notes {
                            ui.weak(n);
                        }
                    })
                    .response
                    .on_hover_text(STAND_HINT);
                wiggle = ui
                    .add_enabled(movable, egui::Button::new("Wiggle"))
                    .on_hover_text(WIGGLE_HINT)
                    .on_disabled_hover_text(wiggle_off)
                    .clicked();
                rescan = ui
                    .add_enabled(self.stands.finding.is_none(), egui::Button::new("Rescan"))
                    .on_hover_text(RESCAN_HINT)
                    .clicked();
            });
        });
        if pick != self.stations[i].stand {
            applog::info(&format!(
                "{}: stand {}",
                self.station_title(i),
                pick.as_ref().map_or("none".into(), |id| id.detail())
            ));
            self.stations[i].stand = pick;
        }
        if wiggle {
            self.wiggle_stand(i);
        }
        if rescan {
            self.look_for_stands();
        }
    }
}

#[cfg(test)]
#[path = "stand_row_tests.rs"]
mod tests;
