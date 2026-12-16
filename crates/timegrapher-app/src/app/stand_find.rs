//! Find Each Stand's Microphone, beside Look for Stands (#3030, S6b):
//! each stand the last look found wiggles in turn while every free
//! station's microphone listens, and the microphone that hears it
//! loudest, by a clear margin, gets that stand. Core listens and decides
//! ([`timegrapher_core::stand::find_run`]); this page only says which
//! stations listen, which stands move, and what came of it.
//!
//! A station listening is left out: its microphone isn't opened and its
//! stand isn't moved. One stand moves at a time. Nothing is paired that
//! Find didn't hear: "Couldn't tell" leaves the stand as it was, and the
//! user pairs it with Wiggle and the menus.

use super::*;
use std::sync::mpsc::{self, Receiver};
use timegrapher_core::stand::find::{couldnt_tell_text, Detail, Finding};
use timegrapher_core::stand::find_run::{self, FindFault};
use timegrapher_core::stand::pairing::StandId;

/// Which of the microphones (input ids, in order) hears a stand: core's
/// [`find_run::find_stand`], another in tests.
pub(super) type Finder = fn(&StandId, &[String]) -> Result<Finding, FindFault>;

/// Core's Find on this computer's microphones.
fn find_stand(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
    let mics: Vec<&str> = mics.iter().map(String::as_str).collect();
    find_run::find_stand(id, &mics, |m| recording::inputs::open_input(Some(m), None))
}

/// Find: running, or what the last one said.
pub(crate) struct Finds {
    finder: Finder,
    running: Option<Running>,
    /// What the last Find said, a line for each stand.
    pub(super) said: Vec<String>,
}

impl Default for Finds {
    fn default() -> Finds {
        Finds {
            finder: find_stand,
            running: None,
            said: Vec::new(),
        }
    }
}

/// A Find running: the stands it moves, in turn; the stations it listens
/// on; and each stand's answer as it comes.
struct Running {
    rx: Receiver<(usize, Result<Finding, FindFault>)>,
    stands: Vec<(StandId, String)>,
    stations: Vec<usize>,
    /// Each of those stations' microphone and name when Find began.
    mics: Vec<String>,
    names: Vec<String>,
    got: Vec<Option<Result<Finding, FindFault>>>,
    /// Stands left alone, as lines for when it ends.
    left: Vec<String>,
}

const FIND_HINT: &str = "Turn each stand a few degrees and back, one at a time, and give it to \
                         the station whose microphone clearly hears it loudest. A station listening is \
                         left out.";

impl Finds {
    /// Whether a Find is running.
    pub(super) fn running(&self) -> bool {
        self.running.is_some()
    }

    /// A Find running that never answers, in a test.
    #[cfg(test)]
    pub(super) fn held() -> Finds {
        let (_tx, rx) = mpsc::channel();
        let running = Running {
            rx,
            stands: Vec::new(),
            stations: Vec::new(),
            mics: Vec::new(),
            names: Vec::new(),
            got: Vec::new(),
            left: Vec::new(),
        };
        Finds {
            running: Some(running),
            ..Finds::default()
        }
    }

    #[cfg(test)]
    pub(super) fn with(finder: Finder) -> Finds {
        Finds {
            finder,
            ..Finds::default()
        }
    }
}

impl TimegrapherApp {
    /// The stations whose microphone Find listens on: each with one, not
    /// listening.
    pub(super) fn find_stations(&self) -> Vec<usize> {
        (0..self.stations.len())
            .filter(|&i| !self.station_listening(i) && self.station_mic(i).is_some())
            .collect()
    }

    /// The stands the last look found that Find moves, with their names;
    /// and those it leaves alone, each with why, as a line.
    fn find_stands(&self) -> (Vec<(StandId, String)>, Vec<String>) {
        let mut moved = Vec::new();
        let mut left = Vec::new();
        for s in (self.stands.found.iter()).flat_map(|f| f.stands.iter()) {
            let listening = (0..self.stations.len()).find(|&i| {
                self.stations[i].stand.as_ref() == Some(&s.id) && self.station_listening(i)
            });
            match listening {
                Some(i) => left.push(format!(
                    "{} wasn't moved: {} is listening.",
                    s.name,
                    self.station_title(i)
                )),
                None => moved.push((s.id.clone(), s.name.clone())),
            }
        }
        (moved, left)
    }

    /// Why no station may start to listen now, if it may not: Find has
    /// the free stations' microphones open and moves their stands.
    pub(super) fn find_listens_why(&self) -> Option<String> {
        (self.stands.find.running())
            .then(|| "Wait for Find Each Stand's Microphone to finish".to_string())
    }

    /// Why Find can't start now, if it can't.
    pub(super) fn find_refused(&self) -> Option<&'static str> {
        if self.stands.find.running() {
            Some("Finding now")
        } else if let Some(why) = self.look_refused() {
            // A look or a wiggle has a port open, and Set Up its stand.
            Some(why)
        } else if self.find_stands().0.is_empty() {
            Some("No stand to move: each stand found is on a station that is listening")
        } else if (0..self.stations.len()).all(|i| self.station_mic(i).is_none()) {
            Some("Pick a station's Microphone first")
        } else if self.find_stations().is_empty() {
            Some("No free microphone: every station with one is listening")
        } else {
            None
        }
    }

    /// Start Find, unless [`Self::find_refused`]: on a thread of its own,
    /// one stand after another.
    pub(super) fn find_microphones(&mut self) {
        if self.find_refused().is_some() {
            return;
        }
        let (stands, left) = self.find_stands();
        let stations = self.find_stations();
        let mics: Vec<String> = (stations.iter())
            .filter_map(|&i| self.station_mic(i).map(str::to_string))
            .collect();
        let names: Vec<String> = stations.iter().map(|&i| self.station_title(i)).collect();
        applog::info(&format!(
            "find: {} stand(s), listening on {}",
            stands.len(),
            names.join(", ")
        ));
        let (tx, rx) = mpsc::channel();
        let finder = self.stands.find.finder;
        let ids: Vec<StandId> = stands.iter().map(|s| s.0.clone()).collect();
        let heard_on = mics.clone();
        std::thread::spawn(move || {
            for (k, id) in ids.iter().enumerate() {
                if tx.send((k, finder(id, &heard_on))).is_err() {
                    return;
                }
            }
        });
        self.stands.find.said.clear();
        self.stands.find.running = Some(Running {
            rx,
            got: vec![None; stands.len()],
            stands,
            stations,
            mics,
            names,
            left,
        });
    }

    /// Take in each stand's answer as it comes; once every stand has
    /// answered, or the thread ended, pair them.
    pub(super) fn poll_find(&mut self, ctx: &egui::Context) {
        let Some(run) = &mut self.stands.find.running else {
            return;
        };
        loop {
            match run.rx.try_recv() {
                Ok((k, answer)) => {
                    if let Some(slot) = run.got.get_mut(k) {
                        *slot = Some(answer);
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        }
        if let Some(run) = self.stands.find.running.take() {
            self.found_microphones(run);
        }
    }

    /// Every stand has answered: pair each with the station Find heard it
    /// on, where no other stand was heard loudest there too, and say so.
    fn found_microphones(&mut self, run: Running) {
        let names = &run.names;
        let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let heard: Vec<Option<usize>> = (run.got.iter())
            .map(|g| match g {
                Some(Ok(f)) => f.input(),
                _ => None,
            })
            .collect();
        let paired = find_run::one_each(&heard);
        let mut said = Vec::new();
        for (((id, stand), got), pick) in run.stands.iter().zip(&run.got).zip(&paired) {
            let line = match got {
                Some(Ok(finding)) => {
                    applog::info(&format!(
                        "find {stand}: {}",
                        Detail {
                            finding,
                            names: &name_refs
                        }
                    ));
                    let station = pick.and_then(|m| {
                        Some((*run.stations.get(m)?, run.mics.get(m)?, names.get(m)?))
                    });
                    match station {
                        // The station is still the one Find listened on,
                        // with the same microphone (Walter 218).
                        Some((station, mic, name)) if !self.still_on(station, mic) => {
                            applog::info(&format!(
                                "find {stand}: {name} changed while Find listened"
                            ));
                            format!("Couldn't pair {stand}: {name} changed while Find listened.")
                        }
                        Some((station, _, _)) => {
                            self.pair_found(station, id);
                            format!("{stand}: paired with {}.", self.station_title(station))
                        }
                        None => {
                            if finding.input().is_some() {
                                applog::info(&format!(
                                    "find {stand}: another stand was heard loudest there too"
                                ));
                            }
                            couldnt_tell_text(stand)
                        }
                    }
                }
                Some(Err(FindFault::Wiggle(e))) => {
                    applog::info(&format!("find {stand}: wiggle failed: {}", e.detail));
                    format!(
                        "Couldn't wiggle {stand}: {}.",
                        e.words.trim_end_matches('.')
                    )
                }
                Some(Err(FindFault::Listen { input, detail })) => {
                    let station = names.get(*input).map_or("a station", String::as_str);
                    applog::info(&format!("find {stand}: {station}'s microphone: {detail}"));
                    format!("Couldn't listen for {stand} on {station}'s microphone.")
                }
                None => {
                    applog::info(&format!("find {stand}: no answer"));
                    format!("Find stopped before {stand} moved.")
                }
            };
            said.push(line);
        }
        said.extend(run.left);
        self.stands.find.said = said;
    }

    /// Whether station `station` is still there, on microphone `mic`, as
    /// when Find began.
    fn still_on(&self, station: usize, mic: &str) -> bool {
        station < self.stations.len() && self.station_mic(station) == Some(mic)
    }

    /// Station `station` has stand `id` now; no other station has it.
    fn pair_found(&mut self, station: usize, id: &StandId) {
        for (j, s) in self.stations.iter_mut().enumerate() {
            if j != station && s.stand.as_ref() == Some(id) {
                s.stand = None;
            }
        }
        applog::info(&format!(
            "{}: stand {} (found)",
            self.station_title(station),
            id.detail()
        ));
        self.stations[station].stand = Some(id.clone());
    }

    /// What Find says under the buttons: the stand it is moving, or what
    /// the last one found.
    pub(super) fn find_said(&self) -> Vec<String> {
        match &self.stands.find.running {
            Some(run) => {
                let k = run.got.iter().take_while(|g| g.is_some()).count();
                (run.stands.get(k))
                    .map(|(_, name)| vec![format!("Listening for {name}…")])
                    .unwrap_or_default()
            }
            None => self.stands.find.said.clone(),
        }
    }

    /// Find Each Stand's Microphone, beside Look for Stands, once a look
    /// has found a stand.
    pub(super) fn find_button(&mut self, ui: &mut egui::Ui) {
        if (self.stands.found.as_ref()).is_none_or(|f| f.stands.is_empty()) {
            return;
        }
        let words = match self.stands.find.running() {
            true => "Finding Each Stand's Microphone…",
            false => "Find Each Stand's Microphone",
        };
        let refused = self.find_refused();
        if ui
            .add_enabled(refused.is_none(), theme::secondary(ui, words))
            .on_hover_text(FIND_HINT)
            .on_disabled_hover_text(refused.unwrap_or(FIND_HINT))
            .clicked()
        {
            self.find_microphones();
        }
    }
}

#[cfg(test)]
#[path = "stand_find_tests.rs"]
mod tests;
