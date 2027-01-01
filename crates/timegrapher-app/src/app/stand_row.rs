//! A station's Stand row in Settings › Stations (#3030, S5): pick the
//! station's motorised stand from a menu, by hand, and Set Up… it. Find
//! Stands, beside Add Station, opens the pairing screen (#3220,
//! `stand_pairing.rs`), which looks for the stands and finds which
//! microphone hears each. Core finds the stands ([`timegrapher_core::stand::pairing`]);
//! a look takes a moment, so it runs on a thread of its own.
//!
//! Until a look, the page only lists the ports, to say whether the stands
//! the stations keep are connected. Set Up on a station that listens
//! holds its stand while the take goes on (#3348, `set_up_hold.rs`).

use super::stand_find::Finds;
use super::stand_pairing::Pairing;
use super::stand_setup::StandSetup;
use super::*;
use std::sync::mpsc::{self, Receiver};
use timegrapher_core::stand::pairing::{self, Found, FoundStand, StandId};

/// The stands found, and the look running.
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
    /// The Set Up sheet open, if one is: it holds its stand's controller.
    pub(super) setup: Option<StandSetup>,
    /// Each Set Up's flag its thread lets go of as it ends, its stand's
    /// torque off and its controller closed ([`StandSetup::changed`]).
    pub(super) set_ups: Vec<std::sync::Weak<std::sync::atomic::AtomicBool>>,
    /// Find, which wiggles each stand while the free microphones listen.
    pub(super) find: Finds,
    /// The pairing screen, and when it opens (#3220).
    pub(super) pairing: Pairing,
    /// The station whose stand the person said doesn't match its
    /// drawing: Set Up opens on it at Match once it stops listening.
    pub(super) set_up_again: Option<usize>,
    /// Set Up holding its station's stand while the take goes on (#3348).
    pub(super) hold: Option<super::set_up_hold::SetUpHold>,
    /// More stands turning back after Set Up, when All Clear let several
    /// go at once.
    pub(super) backs: Vec<super::set_up_hold::SetUpHold>,
    /// Each station's stand drawn at 6 down on its card in Settings
    /// (#3240), by the station's place; made when first drawn.
    pub(super) card_drawings: Vec<Option<super::stand_drawing::StandDrawing>>,
    /// The Stand pane's drawing (#3286), made when first drawn.
    pub(super) pane_drawing: Option<super::stand_drawing::StandDrawing>,
    /// The Stand pane's stand, position (as it turns, where it goes)
    /// and pose as last read from Set
    /// Up's settings, so they are read once for each position.
    pub(super) pane_pose: Option<(
        timegrapher_core::stand::pairing::StandId,
        super::position::Position,
        Option<timegrapher_core::stand::setup::Pose>,
    )>,
    /// The stand and pose the Stand pane last drew, which it keeps while
    /// a turn under way hasn't read its servos yet.
    pub(super) pane_drawn: Option<(
        timegrapher_core::stand::pairing::StandId,
        timegrapher_core::stand::setup::Pose,
    )>,
    /// The Stand pane shows Details (#3342), over its drawing or not, and
    /// how often it reads them (#3510): kept in the settings.
    pub(super) details_open: bool,
    pub(super) details_on_drawing: bool,
    pub(super) read_every: super::stand_pane::ReadEvery,
    /// The Stand pane's Details: what was read last, and a read under way.
    pub(super) details: super::stand_pane::PaneDetails,
    /// What each stand is doing, by its id ([`super::stand_turn::Motion`]).
    pub(super) motions: std::collections::HashMap<
        timegrapher_core::stand::pairing::StandId,
        std::sync::Arc<super::stand_turn::Motion>,
    >,
    /// What each stand's last Finish left out, by its id, said under its
    /// Stand row; none when it left nothing out (#3310).
    pub(super) missed:
        std::collections::HashMap<timegrapher_core::stand::pairing::StandId, Vec<String>>,
}

impl Default for Stands {
    fn default() -> Stands {
        Stands {
            lister: pairing::connected,
            found: None,
            connected: None,
            finding: None,
            setup: None,
            set_ups: Vec::new(),
            find: Finds::default(),
            pairing: Pairing::default(),
            set_up_again: None,
            hold: None,
            backs: Vec::new(),
            card_drawings: Vec::new(),
            pane_drawing: None,
            pane_pose: None,
            pane_drawn: None,
            details_open: false,
            details_on_drawing: false,
            read_every: Default::default(),
            details: Default::default(),
            motions: Default::default(),
            missed: Default::default(),
        }
    }
}

/// Why a stand the E-STOP holds can't be moved or set up (#3293).
pub(super) const HELD_FIRST: &str = "Held by E-STOP: All Clear first";

/// Why a station's Stand menu can't be changed while its stand is in use,
/// nor its Microphone menu while a plan runs.
pub(super) const IN_USE: &str =
    "In use: stop the test or plan, or wait for the stand to stop turning";

/// The width of the Stand menu.
const STAND_MENU_W: f32 = 200.0;

const STAND_HINT: &str =
    "The motorised stand this station's watch sits on, if it has one. A stand another station \
     has is greyed out. Find Stands, below, pairs them for you.";

/// Set Up's hint; `zero` is 6 Down as the user names positions.
fn set_up_hint(zero: &str) -> String {
    format!("Tell the app which servo does what and where {zero} is, step by step")
}

const FIND_STANDS_HINT: &str = "Look for motorised stands and find which microphone hears each, \
                                by wiggling one at a time while the free microphones listen.";

/// Why a stand can't move now, or a look can't start: a fixed reason, or
/// one naming a station.
pub(super) type Refusal = Option<std::borrow::Cow<'static, str>>;

impl TimegrapherApp {
    /// Look for stands, unless a look is running: a look opens every
    /// controller no stand is kept for, and a port opens for one at a time.
    pub(super) fn look_for_stands(&mut self) {
        if self.look_refused().is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(pairing::find());
        });
        self.stands.finding = Some(rx);
    }

    /// List which kept stands are connected, once: that opens no port.
    /// At launch too, so the card and the Stand pane know a connected
    /// stand without Settings opened first (Walter 254 on #3290).
    pub(super) fn list_stands(&mut self) {
        if self.stands.connected.is_none() {
            let kept: Vec<StandId> = (self.stations.iter())
                .filter_map(|s| s.stand.clone())
                .collect();
            self.stands.connected = Some(match kept.is_empty() {
                true => Vec::new(),
                false => (self.stands.lister)(&kept),
            });
        }
    }

    /// Stand `id` listed afresh as `listed` (none if unplugged): the list
    /// the card and the Stand pane read follows it, plugged in or out
    /// since launch (Vernon 360 on #3290).
    pub(super) fn stand_listed(&mut self, id: &StandId, listed: &[FoundStand]) {
        let stands = match (&mut self.stands.found, &mut self.stands.connected) {
            (Some(f), _) => &mut f.stands,
            (None, Some(c)) => c,
            (None, None) => return,
        };
        stands.retain(|s| s.id != *id);
        stands.extend(listed.iter().filter(|s| s.id == *id).cloned());
    }

    /// Take in a look that has finished; keep drawing while one runs. The
    /// first time, list which kept stands are connected
    /// ([`Self::list_stands`]).
    pub(super) fn poll_stands(&mut self, ctx: &egui::Context) {
        self.list_stands();
        if let Some(rx) = &self.stands.finding {
            match rx.try_recv() {
                Ok(found) => self.stands_found(found),
                Err(TryRecvError::Disconnected) => self.stands_found(Found::default()),
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
    }

    /// A look found `found`: the pairing screen, if open, shows its stands.
    pub(super) fn stands_found(&mut self, found: Found) {
        for note in found.notes.iter().chain(&found.faults) {
            applog::info(&format!("stands: {note}"));
        }
        self.stands.found = Some(found);
        self.stands.finding = None;
        self.pairing_found();
    }

    /// The stand `id`, if it is connected: as the last look found it, or
    /// before any look, as the ports listed say.
    pub(super) fn found_stand(&self, id: &StandId) -> Option<&FoundStand> {
        let stands = match (&self.stands.found, &self.stands.connected) {
            (Some(f), _) => &f.stands,
            (None, Some(c)) => c,
            (None, None) => return None,
        };
        stands.iter().find(|s| s.id == *id)
    }

    /// Whether the page knows which stands are connected: after a look,
    /// or once the ports are listed.
    pub(super) fn stands_known(&self) -> bool {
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

    /// Why station `i`'s stand can't be moved now, if it can't: one stand
    /// moves at a time. Set Up on a station that listens holds its stand
    /// while the take goes on (#3348).
    pub(super) fn stand_move_refused(&self, i: usize) -> Refusal {
        let found =
            (self.stations[i].stand.as_ref()).is_some_and(|id| self.found_stand(id).is_some());
        if !found {
            Some("Pick a stand that is connected".into())
        } else if self.e_stop_holds(i) {
            // Nothing moves a held stand until All Clear (#3293).
            Some(HELD_FIRST.into())
        } else if let Some(w) = self.card_turning_words() {
            Some(w.into())
        } else if self.stands.setup.is_some() {
            Some("Wait for Set Up to close".into())
        } else if self.stands.finding.is_some() {
            // A look opens every controller, and a port opens for one at a
            // time (Vernon 239).
            Some("Wait while the app looks for stands".into())
        } else if self.stands.find.running() {
            Some("Wait for Find to finish".into())
        } else {
            None
        }
    }

    /// Station `i`'s stand as messages name it: by the station, "Station
    /// 1's stand" (#3260).
    pub(super) fn stand_called(&self, i: usize) -> String {
        pairing::called(Some(&self.station_title(i)), "")
    }

    /// How station `i`'s Stand menu names its stand: by the station, as
    /// every paired stand is named (#3260).
    fn stand_label(&self, i: usize) -> String {
        let Some(id) = &self.stations[i].stand else {
            return "No Stand".into();
        };
        let own = pairing::THIS_STATIONS_STAND;
        match self.found_stand(id) {
            None if self.stands_known() => format!("{own} (not connected)"),
            _ => own.into(),
        }
    }

    /// The words under station `i`'s Stand row, and whether they warn.
    pub(super) fn stand_caption(&self, i: usize) -> (String, bool) {
        let Some(id) = &self.stations[i].stand else {
            return ("A motorised stand, if the watch sits on one.".into(), false);
        };
        if self.stands.finding.is_some() {
            return ("Looking for stands…".into(), false);
        }
        match self.found_stand(id) {
            Some(s) if !s.set_up => ("Not set up yet.".to_string(), false),
            // What its Finish left out, said here, not on a screen of
            // its own (#3310).
            Some(_) => match self.stands.missed.get(id) {
                Some(missed) => (format!("Set up. {}", missed.join(" ")), false),
                None => ("Set up.".into(), false),
            },
            None => (format!("Not connected: {}.", id.detail()), true),
        }
    }

    /// Why a stand move, Set Up or a look waits while a Current Position
    /// card's stand turns the watch, naming that card's station: its port
    /// opens for one at a time (Hugh 195 on #3237, Hugh 197 on #3246).
    pub(super) fn card_turning_words(&self) -> Option<String> {
        let b = self.benches().find(|b| b.test.card_turn.is_some())?;
        Some(self.wait_for_turn(b.station))
    }

    /// Wait for station `i`'s stand, which turns the watch.
    pub(super) fn wait_for_turn(&self, i: usize) -> String {
        format!(
            "Wait for {}'s stand to stop turning the watch",
            self.station_title(i)
        )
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

    /// Why a look can't start now, if it can't: one look at a time, and
    /// none while a stand moves (its port is open), nor while the E-STOP
    /// holds one, as Find moves stands (#3417).
    pub(super) fn look_refused(&self) -> Refusal {
        if self.e_stop.is_some() {
            Some(HELD_FIRST.into())
        } else if self.stands.finding.is_some() {
            Some("Looking for stands now".into())
        } else if let Some(w) = self.card_turning_words() {
            Some(w.into())
        } else if self.stands.setup.is_some() {
            Some("Wait for Set Up to close".into())
        } else if self.stands.find.running() {
            Some("Wait for Find to finish".into())
        } else if self.probe.sensor.now().looking {
            // Both looks open the same ports.
            Some("Looking for a temperature sensor now".into())
        } else {
            None
        }
    }

    /// Why station `i`'s Stand menu can't be changed now, if it can't: the
    /// E-STOP holds a stand, or a test, plan or turn has this one (#3416),
    /// a plan between its steps too (#4219).
    pub(super) fn stand_pick_refused(&mut self, i: usize) -> Refusal {
        let in_use = |a: &mut Self| {
            let b = a.bench_index_of(i)?;
            a.with_bench(b, |a| a.plan_running() || !a.bench_stands().is_empty())
        };
        if self.e_stop.is_some() {
            Some(HELD_FIRST.into())
        } else if self.set_up_holds(i) || in_use(self) == Some(true) {
            Some(IN_USE.into())
        } else {
            None
        }
    }

    /// Find Stands, beside Add Station: opens the pairing screen, which
    /// looks for the stands (#3220).
    pub(super) fn find_stands_button(&mut self, ui: &mut egui::Ui) {
        let refused = self.look_refused();
        if ui
            .add_enabled(refused.is_none(), theme::secondary(ui, "Find Stands"))
            .on_hover_text(FIND_STANDS_HINT)
            .on_disabled_hover_text(refused.as_deref().unwrap_or(FIND_STANDS_HINT))
            .clicked()
        {
            self.open_pairing();
        }
    }

    /// Station `i`'s Stand row: the menu and Set Up….
    pub(super) fn stand_row(&mut self, g: &mut theme::Group<'_>, i: usize) {
        let (caption, warn) = self.stand_caption(i);
        let caption = match warn {
            true => theme::Caption::Alert(theme::Alert::Warning, &caption),
            false => theme::Caption::Text(&caption),
        };
        // Each stand as this station's menu names it (#3260): its own
        // stand as such, one another station has by that station, a free
        // one by its letter.
        let mine = self.stations[i].stand.as_ref();
        let choices: Vec<(FoundStand, String, Option<String>)> = (self.stands.found.iter())
            .flat_map(|f| f.stands.iter())
            .map(|s| {
                let held = self.stand_held_by(&s.id, i);
                let named = match mine == Some(&s.id) {
                    true => pairing::THIS_STATIONS_STAND.into(),
                    false => pairing::called(held.as_deref(), &s.name),
                };
                (s.clone(), named, held)
            })
            .collect();
        let label = self.stand_label(i);
        let mut pick = self.stations[i].stand.clone();
        let set_up_off = self.set_up_refused(i);
        let pick_off = self.stand_pick_refused(i);
        let names = self.position_names;
        let mut set_up = None;
        g.row_under("Stand", caption, STAND_HINT, |ui| {
            ui.horizontal(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.add_enabled_ui(pick_off.is_none(), |ui| {
                    let menu = egui::ComboBox::from_id_salt(("stand", i))
                        .selected_text(&label)
                        .width(STAND_MENU_W);
                    let menu = menu.show_ui(ui, |ui| {
                        ui.selectable_value(&mut pick, None, "No Stand");
                        for (s, named, held) in &choices {
                            let r = ui.add_enabled_ui(held.is_none(), |ui| {
                                ui.selectable_value(&mut pick, Some(s.id.clone()), named)
                            });
                            match held {
                                Some(by) => r
                                    .inner
                                    .on_disabled_hover_text(format!("{by} has this stand")),
                                None => r.inner.on_hover_text(&s.detail),
                            };
                        }
                    });
                    (menu.response.on_hover_text(STAND_HINT))
                        .on_disabled_hover_text(pick_off.as_deref().unwrap_or(STAND_HINT));
                });
                let hint = set_up_hint(&timegrapher_core::stand::setup::rest_name(names));
                if ui
                    .add_enabled(set_up_off.is_none(), egui::Button::new("Set Up…"))
                    .on_hover_text(&hint)
                    .on_disabled_hover_text(set_up_off.as_deref().unwrap_or(&hint))
                    .clicked()
                {
                    set_up = Some(ui.ctx().clone());
                }
            });
        });
        if pick != self.stations[i].stand && pick_off.is_none() {
            applog::info(&format!(
                "{}: stand {}",
                self.station_title(i),
                pick.as_ref().map_or("none".into(), |id| id.detail())
            ));
            self.stations[i].stand = pick;
        }
        if let Some(ctx) = set_up {
            self.set_up_stand(&ctx, i);
        }
    }
}

#[cfg(test)]
#[path = "stand_row_tests.rs"]
pub(super) mod tests;
