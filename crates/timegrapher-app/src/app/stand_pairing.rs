//! Pairing stands and microphones (#3220, Hugh 189's spec, the owner's
//! pick B): the app lists the ports every few seconds, opening none, and
//! when a stand no station keeps is plugged in, at launch or later, or a
//! kept pair can't be told from a twin's, the pairing screen opens. It
//! opens on its own until it is closed once for that stand, and that is
//! kept with the settings; for a board that may be a twin's, at each launch.
//! It shows each such stand as a tile. **Find Pairs** wiggles one stand at
//! a time while every free microphone listens (`stand_find.rs`); the
//! microphone that hears it lights up on its tile. **Pair Only** keeps
//! what was heard; **Pair and Set Up** then runs Set Up for each stand
//! newly paired, in turn. A microphone no station has that hears a stand
//! gets a new station. With one free microphone and one stand, they are
//! paired at once, with no move.
//!
//! Nothing moves without the press, and a pair that may be a twin's is
//! never used without its Check: Find hearing it on its own station's
//! microphone. Once a pair is sure, its stand and microphone are kept by
//! where they are plugged in, so each is asked about at most once.

use super::stand_drawing::{Pose, StandDrawing};
use super::stand_find::{left_out_line, Heard, LeftOut, Mic};
use super::*;
use crate::away::Away;
use crate::settings::Tape;
use std::collections::BTreeMap;
use std::time::Instant;
use timegrapher_core::capture::InputDevice;
use timegrapher_core::stand::pairing::{self, Kept, Listed, StandId, LIST_EVERY_S};

/// The inputs being listed: none if they couldn't be.
type Listing = Away<Option<Vec<InputDevice>>>;

/// The pairing screen, and what decides when it opens.
pub(crate) struct Pairing {
    /// The screen is open.
    pub(super) open: bool,
    /// Lists the ports: [`pairing::listed`], another in tests.
    lister: fn(&[StandId]) -> Listed,
    /// Keeps a sure stand by its board's own key: [`pairing::keep_again`],
    /// another in tests.
    rekey: fn(&StandId) -> Result<Option<StandId>, String>,
    /// Lists the inputs again, so a microphone plugged in since is offered:
    /// [`recording::inputs::list`] on a thread of its own, as the sound
    /// system can take seconds to answer and the E-STOP can't wait for it
    /// (#4675). None in tests unless given.
    inputs: fn() -> Listing,
    /// When the inputs were last asked for while the screen is open.
    inputs_at: Option<Instant>,
    /// The inputs asked for, until they are taken in.
    listing: Option<Listing>,
    /// The ports as the screen opened, until its first listing has ended.
    opening: Option<Listed>,
    /// The look for stands ended before that listing: its tiles wait.
    look_waits: bool,
    /// When the ports were last listed.
    listed_at: Option<Instant>,
    /// The ports listed last; `None` before the first listing (launch).
    ports: Option<Vec<String>>,
    /// The screen has opened on its own since the launch or the last
    /// plug-in: it doesn't again until the next (Not Now).
    asked: bool,
    /// What the open screen asks about ([`TimegrapherApp::to_ask`]).
    opened_for: BTreeMap<String, String>,
    /// What it has been closed for
    /// ([`Settings::stands_asked`](crate::settings::Settings::stands_asked)).
    pub(super) stands_asked: BTreeMap<String, String>,
    /// The kept stands whose pair is unsure, as the screen opened.
    checks: Vec<StandId>,
    /// One tile for each stand to pair, once the look has found them.
    pub(super) tiles: Vec<Tile>,
    /// The E-STOP stopped the last Find: said until the next.
    stopped: bool,
    /// The stands Pair and Set Up still has to set up, in turn.
    set_up_next: Vec<StandId>,
    /// The microphones as the settings kept them, while no Check or sure
    /// launch has said a station's is surely that one (#3220): each is
    /// written back as it was. Any other is written by where it is
    /// plugged in ([`capture::kept_id`]).
    pub(super) read_mics: Vec<String>,
    /// Where each input was plugged in when it was last listed
    /// ([`capture::kept_id`]), by its id. One unplugged since keeps its
    /// place (#4116).
    pub(super) mic_ports: BTreeMap<String, String>,
    /// The card last seen in each USB port
    /// ([`Settings::mic_cards`](crate::settings::Settings::mic_cards)).
    pub(super) mic_cards: BTreeMap<String, String>,
}

impl Default for Pairing {
    fn default() -> Pairing {
        Pairing {
            open: false,
            // Tests never list this computer's ports: a stand plugged into
            // a runner would open the screen (#3220).
            lister: if cfg!(test) {
                nothing_listed
            } else {
                pairing::listed
            },
            rekey: if cfg!(test) {
                |_| Ok(None)
            } else {
                pairing::keep_again
            },
            #[cfg(not(test))]
            inputs: || Away::run("list inputs", || recording::inputs::list().ok()),
            #[cfg(test)]
            inputs: || Away::answered(None),
            inputs_at: None,
            listing: None,
            opening: None,
            look_waits: false,
            listed_at: None,
            ports: None,
            asked: false,
            opened_for: BTreeMap::new(),
            stands_asked: BTreeMap::new(),
            checks: Vec::new(),
            tiles: Vec::new(),
            stopped: false,
            set_up_next: Vec::new(),
            read_mics: Vec::new(),
            mic_ports: BTreeMap::new(),
            mic_cards: BTreeMap::new(),
        }
    }
}

impl Pairing {
    /// Microphone `m` as the settings keep it: as they gave it, unless
    /// it is `sure`ly the one meant, else by where it was plugged in when last listed, even
    /// unplugged since (#4116).
    pub(super) fn mic_kept(&self, m: &str, sure: bool) -> String {
        match self.mic_ports.get(m) {
            _ if !sure && self.read_mics.iter().any(|r| r == m) => m.to_string(),
            Some(port) => port.clone(),
            None => recording::inputs::kept_id(m),
        }
    }

    /// Whether the card called `m` is in another port than when it was
    /// last listed. Asks the system for its cards, not for the inputs.
    pub(super) fn mic_moved(&self, m: &str) -> bool {
        let now = recording::inputs::kept_id(m);
        now != m && self.mic_ports.get(m).is_some_and(|was| *was != now)
    }
}

/// No controller plugged in.
fn nothing_listed(kept: &[StandId]) -> Listed {
    Listed {
        kept: vec![Kept::Missing; kept.len()],
        ..Listed::default()
    }
}

/// A stand to pair, on the screen.
pub(super) struct Tile {
    pub(super) id: StandId,
    /// "Stand A", as the look named it; a Check tile's, "Station 1's stand".
    pub(super) name: String,
    /// The station whose unsure pair this is: a Check tile.
    pub(super) check: Option<usize>,
    pub(super) state: State,
    /// The microphones the last Find for it left out, each with why.
    pub(super) left_out: LeftOut,
    drawing: Option<StandDrawing>,
}

/// Where a tile stands.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum State {
    /// Before Find Pairs.
    Ready,
    /// Find has it to move: waiting its turn, or moving.
    Finding,
    Heard(Heard),
    /// The station keeping it is listening: it isn't moved.
    Listening(usize),
}

impl Pairing {
    #[cfg(test)]
    pub(super) fn with(
        lister: fn(&[StandId]) -> Listed,
        rekey: fn(&StandId) -> Result<Option<StandId>, String>,
    ) -> Pairing {
        Pairing {
            lister,
            rekey,
            ..Pairing::default()
        }
    }

    /// Close the screen: it doesn't open on its own again for what it
    /// asked about. A pair in doubt stays in doubt.
    fn close(&mut self) {
        self.open = false;
        self.stands_asked.append(&mut self.opened_for);
    }

    /// The tiles heard on a microphone: what Pair keeps.
    fn heard(&self) -> usize {
        (self.tiles.iter())
            .filter(|t| matches!(t.state, State::Heard(Heard::On(_))))
            .count()
    }

    /// The tiles paired: heard on a microphone, or a Check's, whose
    /// station keeps it already (#3307).
    fn paired(&self) -> usize {
        (self.tiles.iter())
            .filter(|t| t.check.is_some() || matches!(t.state, State::Heard(Heard::On(_))))
            .count()
    }
}

const NOT_NOW_HINT: &str = "Close this. Settings › Stations › Find Stands opens it again.";
const FIND_PAIRS_HINT: &str =
    "Wiggle each stand a few degrees and back, one at a time, while every \
     free microphone listens. A Quick Listen stops first; a watch's take goes on.";
const PAIR_HINT: &str = "Keep each stand with the station whose microphone heard it";
const PAIR_SET_UP_HINT: &str =
    "Keep each stand with the station whose microphone heard it, then set up each new pair in turn";
const PICK_HINT: &str =
    "Keep the stands heard, then pick this stand's station by hand in Settings › Stations";
const NO_MIC: &str = "No free microphone to listen on. Plug one in, or stop a watch's take.";
/// Under the question once the E-STOP stopped Find Pairs.
const STOPPED: &str = "The E-STOP stopped Find Pairs.";
/// Under the question while the E-STOP holds a stand.
const HELD: &str = "Held by E-STOP. To find pairs, click Not Now, then All Clear…";

impl TimegrapherApp {
    /// List the ports every [`LIST_EVERY_S`], and open the pairing screen
    /// once at launch or after a plug-in for what it hasn't been closed for
    /// before ([`Self::to_ask`]), or when a kept stand's board may be a
    /// twin's. At launch, every sure pair is kept by where it is plugged
    /// in.
    pub(super) fn pairing_tick(&mut self, ctx: &egui::Context) {
        let every = Duration::from_secs_f64(LIST_EVERY_S);
        let p = &self.stands.pairing;
        if p.listed_at.is_some_and(|t| t.elapsed() < every) {
            return;
        }
        // Not while a port is open, or the screen or the microphone's set
        // up is in front.
        let busy = self.look_refused().is_some() || p.open || self.setup_sheet;
        if busy {
            return;
        }
        self.stands.pairing.listed_at = Some(Instant::now());
        ctx.request_repaint_after(every);
        // A microphone's doubt needs the inputs listed.
        if self.stations.iter().any(|s| s.stand.is_some()) {
            self.ensure_devices();
        }
        let listed = self.listed();
        let p = &mut self.stands.pairing;
        let launch = p.ports.is_none();
        let plugged =
            (listed.ports.iter()).any(|q| p.ports.as_ref().is_none_or(|was| !was.contains(q)));
        p.ports = Some(listed.ports.clone());
        if launch || plugged {
            p.asked = false;
        }
        if launch {
            self.keep_sure_pairs(&listed);
        }
        let p = &self.stands.pairing;
        let ask = self.to_ask(&listed);
        let new = ask.iter().any(|(k, v)| p.stands_asked.get(k) != Some(v));
        // A pair in doubt that nothing kept can answer for.
        let mut checks = self.unsure_pairs(&listed).into_iter();
        let doubt = checks.any(|id| !ask.contains_key(&id.detail()));
        if !p.asked && (new || doubt) {
            // How many, never which: the log goes in public reports.
            applog::info(&format!(
                "pairing: opened for {} controllers no station has, {} pairs to check",
                listed.unkept.len(),
                self.unsure_pairs(&listed).len()
            ));
            self.stands.pairing.asked = true;
            self.open_pairing();
        }
    }

    /// The ports listed for the stands the stations keep, in station order.
    fn listed(&self) -> Listed {
        let kept: Vec<StandId> = self
            .stations
            .iter()
            .filter_map(|s| s.stand.clone())
            .collect();
        (self.stands.pairing.lister)(&kept)
    }

    /// Each station with a stand, with how listing found its stand.
    fn kept_stands<'a>(&self, listed: &'a Listed) -> impl Iterator<Item = (usize, Kept)> + 'a {
        let with: Vec<usize> = (0..self.stations.len())
            .filter(|&i| self.stations[i].stand.is_some())
            .collect();
        with.into_iter().zip(listed.kept.iter().copied())
    }

    /// Station `i`'s microphone while it is only the one the settings
    /// gave, by its name.
    fn mic_read(&self, i: usize) -> Option<&str> {
        let read = |m: &&str| self.stands.pairing.read_mics.iter().any(|r| r == m);
        self.station_mic(i)
            .filter(|_| !self.stations[i].mic_sure)
            .filter(read)
    }

    /// Whether station `i`'s is a USB microphone still kept by its card's
    /// name.
    pub(super) fn mic_by_name(&self, i: usize) -> bool {
        self.mic_read(i)
            .is_some_and(|m| recording::inputs::kept_id(m) != m)
    }

    /// Whether station `i`'s microphone is still the one the settings kept,
    /// by a name a twin may have now (#3220).
    pub(super) fn mic_unsure(&self, i: usize) -> bool {
        let Some(mic) = self.mic_read(i) else {
            return false;
        };
        let kept = self.stations_kept();
        let others = kept.iter().enumerate().filter(|&(j, _)| j != i);
        let others: Vec<&str> = others.filter_map(|(_, s)| s.mic.as_deref()).collect();
        !capture::kept_mic_sure(&self.devices, mic, &others)
    }

    /// The stands of the kept pairs, plugged in, that may be a twin's.
    fn unsure_pairs(&self, listed: &Listed) -> Vec<StandId> {
        (self.kept_stands(listed))
            .filter(|&(i, k)| k == Kept::Unsure || (k == Kept::Sure && self.mic_unsure(i)))
            .filter_map(|(i, _)| self.stations[i].stand.clone())
            .collect()
    }

    /// What the pairing screen opens for until it is closed once, as the
    /// settings keep it: each controller no station keeps, and each kept
    /// stand whose microphone may be a twin's, with that microphone's name
    /// and USB port, so twins that have changed places are asked about
    /// again (Norm 268 on #4657). Where the port can't be read it is left
    /// out, and asked about at each launch.
    fn to_ask(&self, listed: &Listed) -> BTreeMap<String, String> {
        let mic = |i: usize| {
            let mic = self.station_mic(i)?;
            // Where it is now, else where it was when last listed. Asks
            // the system for its cards: listing the inputs can wait, and
            // the E-STOP with it (Felix 97).
            let port = recording::inputs::usb_port(mic)
                .unwrap_or_else(|| self.stands.pairing.mic_kept(mic, true));
            let known = capture::kept_by_port(&port);
            let stand = self.stations[i].stand.as_ref()?.detail();
            known.then(|| (stand, format!("{mic} at {port}")))
        };
        let doubted = (self.kept_stands(listed))
            .filter(|&(i, k)| k == Kept::Sure && self.mic_unsure(i))
            .filter_map(|(i, _)| mic(i));
        let unkept = listed.unkept.iter().map(|c| (c.clone(), String::new()));
        unkept.chain(doubted).collect()
    }

    /// At launch, keep each sure pair by where it is plugged in.
    fn keep_sure_pairs(&mut self, listed: &Listed) {
        let sure: Vec<usize> = (self.kept_stands(listed))
            .filter(|&(i, k)| k == Kept::Sure && !self.mic_unsure(i))
            .map(|(i, _)| i)
            .collect();
        for i in sure {
            self.keep_pair(i);
        }
    }

    /// Station `i`'s pair is sure: its stand and microphone are kept by
    /// where they are plugged in from now on, and every other stand on its
    /// board by its new key too.
    fn keep_pair(&mut self, i: usize) {
        self.mic_sure(i);
        let Some(id) = self.stations[i].stand.clone() else {
            return;
        };
        match (self.stands.pairing.rekey)(&id) {
            Ok(Some(new)) => {
                applog::info(&format!(
                    "{}: stand kept as {}",
                    self.station_title(i),
                    new.detail()
                ));
                // Every station on that board moves with it, as the
                // stands' file does (Felix 67).
                for s in &mut self.stations {
                    if let Some(moved) = s.stand.as_ref().and_then(|k| k.kept_again(&id, &new)) {
                        s.stand = Some(moved);
                    }
                }
            }
            Ok(None) => {}
            Err(e) => applog::info(&format!("stand not kept again: {e}")),
        }
    }

    /// Station `i`'s microphone is surely the one it has: written by where
    /// it is plugged in from now on.
    pub(super) fn mic_sure(&mut self, i: usize) {
        self.stations[i].mic_sure = true;
        // Another station may still have it by its name.
        let read = |m: &String| (0..self.stations.len()).any(|j| self.mic_read(j) == Some(m));
        let still = self.stands.pairing.read_mics.iter().filter(|m| read(m));
        self.stands.pairing.read_mics = still.cloned().collect();
    }

    /// Open the pairing screen and look for the stands.
    pub(super) fn open_pairing(&mut self) {
        let listed = self.listed();
        self.asks_about(&listed);
        let p = &mut self.stands.pairing;
        (p.open, p.opening, p.look_waits) = (true, Some(listed), false);
        p.stopped = false;
        p.tiles.clear();
        self.relist_inputs();
        self.look_for_stands();
    }

    /// Note what the screen asks about, by the inputs as last listed: as
    /// it opens, and once its first listing is in, as twins may have
    /// changed names since. Both by the ports `listed` as it opened: a
    /// stand plugged in after that isn't on it (Vernon 425 on #4680).
    fn asks_about(&mut self, listed: &Listed) {
        let checks = self.unsure_pairs(listed);
        let ask = self.to_ask(listed);
        let p = &mut self.stands.pairing;
        (p.checks, p.opened_for) = (checks, ask);
    }

    /// The look ended: while the screen is open, a tile for each stand no
    /// station keeps and each unsure pair. One free microphone and one
    /// stand are paired at once, with no move: so not before the inputs
    /// have been listed, as another may have been plugged in.
    pub(super) fn pairing_found(&mut self) {
        if !self.stands.pairing.open {
            return;
        }
        if self.stands.pairing.opening.is_some() {
            self.stands.pairing.look_waits = true;
            return;
        }
        self.not_asked_about();
        let stands = (self.stands.found.iter()).flat_map(|f| f.stands.clone());
        let mut tiles = Vec::new();
        for s in stands {
            let keeper =
                (0..self.stations.len()).find(|&i| self.stations[i].stand.as_ref() == Some(&s.id));
            let check = match keeper {
                Some(i) if self.stands.pairing.checks.contains(&s.id) => Some(i),
                Some(_) => continue,
                None => None,
            };
            let state = match check {
                Some(i) if self.station_taking(i) => State::Listening(i),
                _ => State::Ready,
            };
            // A stand a station has, here to check, goes by that station
            // (#3260); a free one by its letter.
            let keeper = check.map(|i| self.station_title(i));
            tiles.push(Tile {
                name: pairing::called(keeper.as_deref(), &s.name),
                id: s.id,
                check,
                state,
                left_out: Vec::new(),
                drawing: None,
            });
        }
        if let [only] = tiles.as_mut_slice() {
            let mics = self.find_mics(&[], true);
            if let ([(mic, _)], None) = (mics.as_slice(), only.check) {
                only.state = State::Heard(Heard::On(mic.clone()));
            }
        }
        self.stands.pairing.tiles = tiles;
    }

    /// A controller whose port the look couldn't open wasn't asked
    /// about, nor was a Check it then didn't find: closing the screen
    /// doesn't count for them (#4673).
    fn not_asked_about(&mut self) {
        let Some(found) = (self.stands.found.as_ref()).filter(|f| !f.unopened.is_empty()) else {
            return;
        };
        let p = &mut self.stands.pairing;
        for id in &p.checks {
            if !found.stands.iter().any(|s| s.id == *id) {
                p.opened_for.remove(&id.detail());
            }
        }
        p.opened_for.retain(|c, _| !found.unopened.contains(c));
    }

    /// Find Pairs, Wiggle Again: Find moves the stands of tiles `which`.
    /// None while the E-STOP holds a stand (#3417).
    pub(super) fn find_pairs(&mut self, which: &[usize]) {
        if self.e_stop.is_some() {
            return;
        }
        let tiles = &self.stands.pairing.tiles;
        let stands: Vec<StandId> = which
            .iter()
            .filter_map(|&k| tiles.get(k))
            .map(|t| t.id.clone())
            .collect();
        let mics = self.pairing_mics();
        if mics.is_empty() {
            return;
        }
        // A listing under way isn't taken in while Find listens.
        self.stands.pairing.listing = None;
        // A Quick Listen on a microphone Find listens on stops first.
        for (m, _) in &mics {
            if let Mic::Station(i) = *m {
                self.stop_listening_for(i);
            }
        }
        self.stands.pairing.stopped = false;
        for &k in which {
            self.stands.pairing.tiles[k].state = State::Finding;
            self.stands.pairing.tiles[k].left_out.clear();
        }
        self.find_microphones(stands, mics);
    }

    /// The microphones Find would listen on now: every free one, with the
    /// microphones of the stations whose pair a tile checks.
    pub(super) fn pairing_mics(&self) -> Vec<(Mic, String)> {
        let tiles = &self.stands.pairing.tiles;
        let checking: Vec<StandId> = (tiles.iter())
            .filter(|t| t.check.is_some())
            .map(|t| t.id.clone())
            .collect();
        // A microphone another tile was heard on is that tile's: Wiggle
        // Again never pairs two stands with it (Vernon 330).
        let held = |m: &Mic| (tiles.iter()).any(|t| t.state == State::Heard(Heard::On(m.clone())));
        (self.find_mics(&checking, false).into_iter())
            .filter(|(m, _)| !held(m))
            .collect()
    }

    /// List the inputs again, so a microphone plugged in since is offered
    /// (Vernon 330): as the screen opens, and every [`LIST_EVERY_S`] while
    /// it is open and Find isn't listening. The window draws on meanwhile;
    /// [`Self::take_listing`] takes them in.
    fn relist_inputs(&mut self) {
        let p = &mut self.stands.pairing;
        p.inputs_at = Some(Instant::now());
        p.listing = Some((p.inputs)());
        self.take_listing();
    }

    /// Take in the inputs asked for, once they are listed; if they couldn't
    /// be, the last listed stay. A take's microphone is never changed under
    /// it, even if a listing leaves it out (Vernon 330). The screen's first
    /// listing ended, it knows what it asks about, and shows the stands
    /// found meanwhile.
    fn take_listing(&mut self) {
        let Some(answer) = (self.stands.pairing.listing.as_ref()).and_then(Away::answer) else {
            return;
        };
        self.stands.pairing.listing = None;
        if let Ok(Some(devices)) = answer {
            self.inputs_listed(devices);
        }
        if let Some(listed) = self.stands.pairing.opening.take() {
            self.asks_about(&listed);
            if std::mem::take(&mut self.stands.pairing.look_waits) {
                self.pairing_found();
            }
        }
    }

    /// The screen has no tiles to show yet: the look for stands, or the
    /// screen's first listing of the inputs, hasn't ended.
    fn pairing_looks(&self) -> bool {
        self.stands.finding.is_some() || self.stands.pairing.opening.is_some()
    }

    /// Pick by Hand: keep the stands heard, then open Settings › Stations
    /// to pick the rest from each station's Stand menu.
    pub(super) fn pick_by_hand(&mut self) {
        self.pair_heard(false);
        self.open_settings(Tab::Stations);
    }

    /// The screen's title: what the tiles are, or why there are none.
    pub(super) fn pairing_title(&self) -> String {
        let n = self.stands.pairing.tiles.len();
        let found = (self.stands.found.iter()).any(|f| !f.stands.is_empty());
        let unopened = (self.stands.found.iter()).any(|f| !f.unopened.is_empty());
        match n {
            _ if self.pairing_looks() => "Looking for stands…".into(),
            0 if unopened => "Couldn't look for every stand".into(),
            0 if found => "Every stand plugged in is paired".into(),
            0 => "No stand found".into(),
            1 => "Stand to pair".into(),
            n => format!("{n} stands to pair"),
        }
    }

    /// Find's answer for stand `id`, with nothing left out.
    #[cfg(test)]
    pub(super) fn pairing_heard(&mut self, id: &StandId, heard: Heard) {
        self.pairing_heard_without(id, heard, Vec::new());
    }

    /// Find's answer for stand `id`, and the microphones it left out.
    pub(super) fn pairing_heard_without(&mut self, id: &StandId, heard: Heard, left_out: LeftOut) {
        if let Some(t) = (self.stands.pairing.tiles.iter_mut()).find(|t| t.id == *id) {
            t.state = State::Heard(heard);
            t.left_out = left_out;
        }
    }

    /// The E-STOP stopped Find (#3417): nothing it heard is kept, and its
    /// stands wait for Find Pairs again.
    pub(super) fn pairing_stopped(&mut self) {
        applog::info("find: stopped by the E-STOP");
        self.stands.pairing.stopped = true;
        for t in &mut self.stands.pairing.tiles {
            if t.state == State::Finding {
                t.state = State::Ready;
            }
        }
    }

    /// Stop station `i` listening, then find its stand's microphone.
    fn stop_and_find(&mut self, i: usize, k: usize) {
        self.stop_listening_for(i);
        if !self.station_listening(i) {
            self.find_pairs(&[k]);
        }
    }

    /// Stop station `i` listening, if it is.
    fn stop_listening_for(&mut self, i: usize) {
        for b in 0..self.bench_count() {
            self.with_bench(b, |app| {
                if app.bench.listens_for(i) && app.bench.running() {
                    app.stop();
                }
            });
        }
    }

    /// Pair Only, Pair and Set Up: each stand heard goes to the station
    /// whose microphone heard it, a new one for a microphone no station
    /// has; a Check heard on its own station makes that pair sure. Then
    /// the screen closes, and with `set_up`, Set Up opens for each stand
    /// newly paired, in turn.
    pub(super) fn pair_heard(&mut self, set_up: bool) {
        let tiles = std::mem::take(&mut self.stands.pairing.tiles);
        let mut fresh = Vec::new();
        for t in tiles {
            let State::Heard(Heard::On(mic)) = t.state else {
                continue;
            };
            let i = match mic {
                Mic::Station(i) if i < self.stations.len() => i,
                Mic::Station(_) => continue,
                Mic::Free(input) => self.add_station_on(Some(input)),
            };
            if self.stations[i].stand.as_ref() == Some(&t.id) {
                self.keep_pair(i);
                continue;
            }
            self.pair_found(i, &t.id);
            self.mic_sure(i);
            fresh.push(t.id);
        }
        self.stands.pairing.close();
        if set_up && !fresh.is_empty() {
            self.open_settings(Tab::Stations);
            self.stands.pairing.set_up_next = fresh;
        }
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

    /// Pair and Set Up: once Set Up has closed, open it for the next stand
    /// newly paired, stopping its station's Quick Listen first. Settings
    /// closed ends the turn.
    pub(super) fn set_up_next(&mut self, ctx: &egui::Context) {
        if self.settings_tab.is_none() {
            self.stands.pairing.set_up_next.clear();
            return;
        }
        if self.stands.setup.is_some() || self.stands.pairing.set_up_next.is_empty() {
            return;
        }
        let id = self.stands.pairing.set_up_next.remove(0);
        if let Some(i) =
            (0..self.stations.len()).find(|&i| self.stations[i].stand.as_ref() == Some(&id))
        {
            // A Quick Listen stops first, as for Find Pairs; a watch's take
            // goes on, and Set Up says so (Walter 231, Hugh 194).
            if !self.station_taking(i) {
                self.stop_listening_for(i);
            }
            self.set_up_stand(ctx, i);
        }
    }

    /// The pairing screen, over the whole window, while open.
    pub(super) fn pairing_screen(&mut self, ctx: &egui::Context) {
        if !self.stands.pairing.open {
            return;
        }
        self.poll_stands(ctx);
        let every = Duration::from_secs_f64(LIST_EVERY_S);
        if !self.stands.find.running() {
            self.take_listing();
            let p = &self.stands.pairing;
            if p.listing.is_none() && stand_watch::due(p.inputs_at, every) {
                self.relist_inputs();
            }
            // Until it is in, looked at again soon.
            ctx.request_repaint_after(match self.stands.pairing.listing {
                Some(_) => Duration::from_millis(100),
                None => every,
            });
        }
        let window = ctx.content_rect();
        let inner = window.shrink(theme::inset(window.width()));
        let frame = egui::Frame::popup(&ctx.style()).inner_margin(egui::Margin::same(20));
        let room = inner.size() - frame.total_margin().sum();
        let mut act = None;
        let modal = theme::sheet(egui::Id::new("pair stands"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_size(room);
                ui.set_max_size(room);
                ui.spacing_mut().item_spacing.y = 10.0;
                act = self.pairing_page(ui, room.x);
            });
        if self.stands.find.running() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if modal.should_close() {
            act = Some(Act::NotNow);
        }
        match act {
            Some(Act::NotNow) => self.stands.pairing.close(),
            Some(Act::FindPairs(which)) => self.find_pairs(&which),
            Some(Act::StopAndFind(i, k)) => self.stop_and_find(i, k),
            Some(Act::PickByHand) => self.pick_by_hand(),
            Some(Act::Pair { set_up }) => self.pair_heard(set_up),
            None => {}
        }
    }

    /// The line under the question: why Find Pairs is greyed, `no_mic` if
    /// none is free, or that the E-STOP stopped it.
    fn find_line(&self, no_mic: bool) -> Option<&'static str> {
        match (self.e_stop.is_some(), no_mic) {
            (true, _) => Some(HELD),
            (false, true) => Some(NO_MIC),
            (false, false) => self.stands.pairing.stopped.then_some(STOPPED),
        }
    }

    /// The screen's page, `w` wide: what the person pressed, if anything.
    fn pairing_page(&mut self, ui: &mut egui::Ui, w: f32) -> Option<Act> {
        let pal = *theme::pal(ui);
        let mut act = None;
        let looking = self.pairing_looks();
        let finding = self.stands.find.running();
        let n = self.stands.pairing.tiles.len();
        let title = self.pairing_title();
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).font(theme::semibold(20.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // With no stand to pair there is nothing to put off (#3462).
                let close = match n == 0 && !looking {
                    true => ui.add(theme::secondary(ui, "Close")),
                    false => ui
                        .add(theme::secondary(ui, "Not Now"))
                        .on_hover_text(NOT_NOW_HINT),
                };
                if close.clicked() {
                    act = Some(Act::NotNow);
                }
            });
        });
        let ready: Vec<usize> = (0..n)
            .filter(|&k| self.stands.pairing.tiles[k].state == State::Ready)
            .collect();
        let headline = |ui: &mut egui::Ui, words: &str| {
            ui.label(RichText::new(words).size(17.0));
        };
        let held = self.e_stop.as_ref().map(|_| stand_row::HELD_FIRST);
        if self.stands.find.stopping() {
            headline(ui, "Stopping…");
        } else if finding {
            headline(ui, "Finding which microphone hears each stand…");
            let sub = "One stand wiggles at a time while every free microphone listens.";
            ui.label(RichText::new(sub).size(13.0).color(pal.text_secondary));
            if w >= WIDE {
                listening_strip(ui, &self.stands.find.levels());
            }
        } else if !ready.is_empty() {
            let no_mic = self.pairing_mics().is_empty();
            let ask = match self.stands.pairing.tiles.as_slice() {
                [only] => format!("Find which microphone hears {}?", only.name),
                _ => "Find which microphone hears each stand?".into(),
            };
            // A long station name wraps, the button after its last word
            // (#3315).
            ui.horizontal_wrapped(|ui| {
                headline(ui, &ask);
                if ui
                    .add_enabled(!no_mic && held.is_none(), theme::primary(ui, "Find Pairs"))
                    .on_hover_text(FIND_PAIRS_HINT)
                    .on_disabled_hover_text(held.unwrap_or(NO_MIC))
                    .clicked()
                {
                    act = Some(Act::FindPairs(ready.clone()));
                }
            });
            if let Some(line) = self.find_line(no_mic) {
                ui.label(RichText::new(line).size(13.0).color(pal.text_secondary));
            }
        }
        let grid_h = ui.available_height() - 60.0;
        theme::scroll(egui::ScrollArea::vertical())
            .max_height(grid_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if let Some(a) = self.pairing_tiles(ui, w) {
                    act = Some(a);
                }
                let notes = (self.stands.found.iter()).flat_map(|f| f.notes.clone());
                for note in notes.filter(|_| !looking) {
                    ui.label(RichText::new(note).size(12.0).color(pal.text_secondary));
                }
            });
        if n == 0 {
            return act;
        }
        act.or(self.pairing_foot(ui, finding, held))
    }

    /// The page's foot, while there are stands to pair: how many are, and
    /// Pair Only and Pair and Set Up, greyed while `finding` or where
    /// `held` says why.
    fn pairing_foot(
        &self,
        ui: &mut egui::Ui,
        finding: bool,
        held: Option<&'static str>,
    ) -> Option<Act> {
        let pal = *theme::pal(ui);
        let mut act = None;
        let n = self.stands.pairing.tiles.len();
        let paired = self.stands.pairing.paired();
        let heard = self.stands.pairing.heard();
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{paired} of {n} paired"))
                        .size(14.0)
                        .color(pal.text_secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can = heard > 0 && !finding && held.is_none();
                    if ui
                        .add_enabled(can, theme::primary(ui, "Pair and Set Up"))
                        .on_hover_text(PAIR_SET_UP_HINT)
                        .on_disabled_hover_text(held.unwrap_or(PAIR_SET_UP_HINT))
                        .clicked()
                    {
                        act = Some(Act::Pair { set_up: true });
                    }
                    if ui
                        .add_enabled(can, theme::secondary(ui, "Pair Only"))
                        .on_hover_text(PAIR_HINT)
                        .on_disabled_hover_text(held.unwrap_or(PAIR_HINT))
                        .clicked()
                    {
                        act = Some(Act::Pair { set_up: false });
                    }
                });
            });
        });
        act
    }

    /// The tiles, three a row at 1400 pt and over, else two; a tile is
    /// that wide however few there are.
    fn pairing_tiles(&mut self, ui: &mut egui::Ui, w: f32) -> Option<Act> {
        let n = self.stands.pairing.tiles.len();
        if n == 0 {
            return None;
        }
        let gap = 16.0;
        let cols = if w >= WIDE { 3 } else { 2 };
        // Inside the scroll area, its bar beside the tiles.
        let room = ui.available_width() - 1.0;
        let tile_w = (room - gap * (cols as f32 - 1.0)) / cols as f32;
        let mut act = None;
        // A new station's name for each microphone no station has, in tile
        // order, as Pair will make them.
        let mut new_names = self.new_station_names();
        for row in (0..n).collect::<Vec<_>>().chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &k in row {
                    if let Some(a) = self.pairing_tile(ui, k, tile_w, &mut new_names) {
                        act = Some(a);
                    }
                }
            });
            ui.add_space(gap - 10.0);
        }
        act
    }

    /// The names Pair gives the new stations, in turn: "Station N" by the
    /// first numbers no station is shown as.
    pub(super) fn new_station_names(&self) -> std::vec::IntoIter<(String, Tape)> {
        let mut taken: Vec<String> = (0..self.stations.len())
            .map(|j| self.station_title(j))
            .collect();
        let mut added: Vec<Station> = self.stations.clone();
        let mut out = Vec::new();
        for _ in 0..self.stands.pairing.tiles.len() {
            let s = super::stations::next_station(&taken, &added);
            taken.push(s.name.clone());
            out.push((s.name.clone(), s.colour.unwrap_or(Tape::ALL[0])));
            added.push(s);
        }
        out.into_iter()
    }

    /// Tile `k`, `w` wide.
    fn pairing_tile(
        &mut self,
        ui: &mut egui::Ui,
        k: usize,
        w: f32,
        new_names: &mut std::vec::IntoIter<(String, Tape)>,
    ) -> Option<Act> {
        let pal = *theme::pal(ui);
        let moving = self.stands.find.moving() == Some(&self.stands.pairing.tiles[k].id);
        let stroke = match moving {
            true => egui::Stroke::new(2.0_f32, pal.accent),
            false => egui::Stroke::new(1.0_f32, pal.separator),
        };
        let mut act = None;
        let pad = 12.0;
        egui::Frame::new()
            .fill(pal.card)
            .stroke(stroke)
            .corner_radius(10.0)
            .inner_margin(egui::Margin::same(pad as i8))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    let inner = w - 2.0 * pad;
                    ui.set_width(inner);
                    let draw_h = inner * 0.55;
                    let t = &mut self.stands.pairing.tiles[k];
                    let pose = tile_pose(moving, ui.input(|i| i.time));
                    let d = t.drawing.get_or_insert_with(|| StandDrawing::new(ui.ctx()));
                    d.show(ui, pose, Vec2::new(inner, draw_h));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&t.name).font(theme::semibold(15.0)));
                        if t.check.is_some() {
                            ui.label(RichText::new("Check").size(13.0).color(pal.accent));
                        }
                    });
                    act = self.tile_state(ui, k, moving, new_names);
                });
            });
        act
    }

    /// What tile `k` says under its drawing, and its buttons.
    fn tile_state(
        &self,
        ui: &mut egui::Ui,
        k: usize,
        moving: bool,
        new_names: &mut std::vec::IntoIter<(String, Tape)>,
    ) -> Option<Act> {
        let pal = *theme::pal(ui);
        let t = &self.stands.pairing.tiles[k];
        let quiet = |ui: &mut egui::Ui, words: &str| {
            ui.add(
                egui::Label::new(RichText::new(words).size(13.0).color(pal.text_secondary)).wrap(),
            );
        };
        // A Find that left microphones out says so under what it heard,
        // so a pair to a neighbouring microphone is never silent (#3307).
        let left_out = |ui: &mut egui::Ui| {
            if let Some((line, why)) = left_out_line(&t.left_out) {
                ui.label(RichText::new(line).size(13.0).color(pal.text_secondary))
                    .on_hover_text(why);
            }
        };
        let held = self.e_stop.as_ref().map(|_| stand_row::HELD_FIRST);
        let mut act = None;
        match &t.state {
            State::Ready => match t.check {
                Some(i) => {
                    ui.horizontal_top(|ui| {
                        super::stations::mark(ui, self.station_mark(i));
                        let kept =
                            format!("Kept by {}. Find Pairs checks it.", self.station_title(i));
                        quiet(ui, &kept);
                    });
                }
                None => quiet(ui, "Not paired yet."),
            },
            State::Finding if self.stands.find.stopping() => quiet(ui, "Stopped"),
            State::Finding if moving => quiet(ui, "Wiggling…"),
            State::Finding if self.stands.find.answered(&t.id) => quiet(ui, "Wiggled"),
            State::Finding => quiet(ui, "Waiting"),
            State::Listening(i) => {
                ui.horizontal_top(|ui| {
                    super::stations::mark(ui, self.station_mark(*i));
                    quiet(ui, &format!("{} is listening.", self.station_title(*i)));
                });
                if ui
                    .add_enabled(held.is_none(), theme::secondary(ui, "Stop and Find"))
                    .on_disabled_hover_text(held.unwrap_or_default())
                    .clicked()
                {
                    act = Some(Act::StopAndFind(*i, k));
                }
            }
            State::Heard(Heard::On(mic)) => {
                let (name, tape, words) = match mic {
                    Mic::Station(i) => (
                        self.station_title(*i),
                        self.station_tape(*i),
                        self.mic_label(*i),
                    ),
                    Mic::Free(_) => {
                        let (name, tape) = new_names
                            .next()
                            .unwrap_or(("New Station".into(), Tape::ALL[0]));
                        (name, tape, self.mic_name(mic))
                    }
                };
                ui.horizontal_top(|ui| {
                    super::stations::mark(ui, (theme::Icon::ServoStand, tape));
                    let name = RichText::new(name).font(theme::semibold(14.0));
                    ui.add(egui::Label::new(name).wrap());
                });
                quiet(ui, &words);
                left_out(ui);
            }
            State::Heard(h) => {
                let words = match h {
                    Heard::Fault(why) => why.as_str(),
                    _ => "Couldn't tell",
                };
                quiet(ui, words);
                if !matches!(h, Heard::Fault(_)) {
                    left_out(ui);
                }
                ui.horizontal(|ui| {
                    let can = held.is_none() && !self.pairing_mics().is_empty();
                    if ui
                        .add_enabled(can, theme::secondary(ui, "Wiggle Again"))
                        .on_hover_text(FIND_PAIRS_HINT)
                        .on_disabled_hover_text(held.unwrap_or(NO_MIC))
                        .clicked()
                    {
                        act = Some(Act::FindPairs(vec![k]));
                    }
                    if ui
                        .add_enabled(held.is_none(), theme::secondary(ui, "Pick by Hand"))
                        .on_hover_text(PICK_HINT)
                        .on_disabled_hover_text(held.unwrap_or(PICK_HINT))
                        .clicked()
                    {
                        act = Some(Act::PickByHand);
                    }
                });
            }
        }
        act
    }
}

/// A press on the screen.
#[derive(Debug, PartialEq)]
enum Act {
    NotNow,
    FindPairs(Vec<usize>),
    StopAndFind(usize, usize),
    PickByHand,
    Pair { set_up: bool },
}

/// The Listening strip while Find runs: each microphone it listens on,
/// [`STRIP_COLS`] a row, its name over a meter to its peak, so the person
/// sees which one hears the stand moving (Hugh 197 on #3250).
fn listening_strip(ui: &mut egui::Ui, levels: &[(String, Option<f64>)]) {
    let pal = *theme::pal(ui);
    let gap = 16.0;
    let each = (ui.available_width() - gap * (STRIP_COLS as f32 - 1.0)) / STRIP_COLS as f32;
    ui.add_space(6.0);
    for row in levels.chunks(STRIP_COLS) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (name, peak) in row {
                ui.vertical(|ui| {
                    ui.set_width(each);
                    ui.label(
                        RichText::new(name)
                            .size(theme::CAPTION_PT)
                            .color(pal.text_secondary),
                    );
                    super::settings_pane::level_bar(ui, each, 10.0, *peak);
                });
            }
        });
    }
    ui.add_space(6.0);
}

/// Meters a row in the Listening strip.
const STRIP_COLS: usize = 4;

/// From this window width up, three tiles a row, and the Listening strip
/// shows while Find runs.
const WIDE: f32 = 1400.0;

/// A tile's drawing: the stand at rest, its rotation swinging a few
/// degrees while Find moves it, at `time` seconds.
fn tile_pose(moving: bool, time: f64) -> Pose {
    let rest = timegrapher_core::stand::setup::rest_pose();
    let swing = match moving {
        true => 6.0 * (time * std::f64::consts::TAU * 0.8).sin(),
        false => 0.0,
    };
    Pose {
        rotation_deg: rest.rotation_deg + swing,
        tilt_deg: rest.tilt_deg,
    }
}

#[cfg(test)]
#[path = "stand_pairing_tests.rs"]
mod tests;
