//! The recording on one bench: the input chosen and its meter, the
//! capture and live analyser, a file being read, the input's clock and
//! the gaps, stalls and faults seen while listening.

use super::*;
use crate::away::Away;

pub(super) mod hearing;
pub(super) mod inputs;
pub(super) mod opening;

type OpeningAgain = Away<Result<(), String>>;

/// Where the sound comes from and what is listening to it.
pub(super) struct Recording {
    pub(super) input: Input,
    /// Whether the inputs were listed on this bench, its own microphone
    /// checked against them. Asking the sound system can take seconds, so
    /// the app lists them only when the
    /// microphone menu opens, Rescan or Add Station is pressed, listening
    /// starts, or a station's card opens one whose name may be another's now.
    pub(super) devices_listed: bool,
    pub(super) device: Option<String>,
    /// The station's own microphone, not plugged in, and the one the
    /// bench listens on meanwhile ([`Self::own_mic`], #4046).
    pub(super) unplugged: Option<(String, Option<String>)>,
    pub(super) file_path: String,
    /// This session began with Quick Listen: kept only by Keep in a
    /// Watch…, or by Save… into Unsorted.
    pub(super) quick_listen: bool,
    /// Quick Listen starts on the first frame (Listen When the App Opens).
    pub(super) listen_pending: bool,
    /// Why the input last failed to open, for its row in Settings; none
    /// once one opens.
    pub(super) input_fault: Option<String>,
    /// The file dialog asked for, shown once the frame lets the app go.
    pub(super) picker: Option<crate::pick::Picker>,
    /// The check at start is still to be made (on the first frame, which
    /// has the context it repaints).
    pub(super) check_pending: bool,
    /// The USB lines of the sound heard here, read as it comes (#1721).
    pub(super) live_usb: Option<live_usb::LiveUsb>,
    pub(super) capture: Option<Capture>,
    /// The capture's stream being opened again after a silence, and when
    /// that began ([`TimegrapherApp::open_silent_again`]).
    pub(super) again: Option<(Instant, Option<OpeningAgain>)>,
    /// What the input said as it went ([`capture::is_gone`]), until sound
    /// comes from it again: silent from then on, with no wait (#4788).
    pub(super) gone: Option<String>,
    /// The input being opened for Listen, off the frame (#2698).
    pub(super) opening_input: Option<opening::Opening>,
    pub(super) live: Option<LiveAnalyzer>,
    /// Counts the takes put on this bench, listened to, opened or the
    /// Bench cleared, so what follows the take can tell a new one: the
    /// Dynamic Poise dial's turn (#1993, Hugh 136).
    pub(super) take_no: u64,
    pub(super) source_label: String,
    pub(super) batch: Option<Batch>,
    /// The Listen button since it last stood in for Stop: see
    /// [`listen_tap`] (#725).
    pub(super) listen_tap: Option<(f64, bool)>,
    pub(super) anchor: Option<Anchor>,
    /// While a take opens: a beat rate its settings change reads nothing
    /// again, the take before least of all (#1241).
    pub(super) opening: bool,
    /// The input's level meter, level control and automatic gain switch.
    pub(super) meter: input_meter::InputMeter,
    /// The microphone heard on headphones: the Listen card's icon, and
    /// Settings > General > Headphones (#2236).
    pub(super) hearing: hearing::Headphones,
    /// The stored clock error of the input this session listens to, if one
    /// was measured (`timegrapher clock measure --save`).
    pub(super) clock: Option<clockstore::DeviceClock>,
    /// The microphone's clock timed against the computer's as its audio
    /// arrives: offered to keep once it has run long enough.
    pub(super) clock_track: Option<ClockTrack>,
    /// The microphone picked when `clock_track` began.
    pub(super) timed_as: Option<String>,
    /// A take kept as its analysis alone as it records (#1514).
    pub(super) kept_live: kept_analysis::Kept,
    /// The jumps in the live sound's beats as of the last pass, to see a
    /// new one.
    pub(super) jumps_seen: Vec<f64>,
    /// When live's first chunk read again took over and why it was not,
    /// as last seen (#1327).
    pub(super) rebuild_seen: RebuildSeen,
    /// How far the strip's anchor has followed live's renumbering of its
    /// beats (#2318).
    pub(super) numbering_seen: timegrapher_core::live::NumberingSeen,
    /// Offer every input the system lists, not just one per microphone.
    pub(super) all_inputs: bool,
    /// When the microphone was opened and when it last sent audio.
    pub(super) opened_at: Instant,
    /// Up to when the sound sent is taken in, while listening runs behind
    /// ([`TimegrapherApp::late_s`]); none once all of it is.
    pub(super) behind: Option<Instant>,
    pub(super) audio_at: Option<Instant>,
    /// Core's gap rule over a live input's blocks: a break where the
    /// computer slept or the input stalled.
    pub(super) gaps: Option<GapWatch>,
    /// What it let through, still to be saved and read.
    pub(super) due: std::collections::VecDeque<Live>,
    /// When the sound was last taken in, to tell when nothing ran at all
    /// (the computer asleep, a dialog open) from an input gone quiet.
    pub(super) polled_at: Instant,
    /// What the soak log counts of this input since its last note.
    pub(super) counts: crate::soak::InputCounts,
    /// The crashes caught here in a row, and when the last was
    /// ([`super::crash`]).
    pub(super) crashes: Option<(u32, Instant)>,
}

impl Recording {
    /// Listen on `other` while the station's own microphone isn't there.
    pub(super) fn stand_in(&mut self, other: Option<String>) {
        if let Some(own) = self.own_mic().map(str::to_string) {
            self.unplugged = Some((own, other.clone()));
        }
        self.device = other;
    }

    /// The station's own microphone while another stands in for it: not
    /// once another has been picked.
    pub(super) fn away(&self) -> Option<&str> {
        let (own, other) = self.unplugged.as_ref()?;
        (*other == self.device).then_some(own)
    }

    /// The microphone the settings keep for the bench's station: its own,
    /// not one standing in for it.
    pub(super) fn own_mic(&self) -> Option<&str> {
        self.away().or(self.device.as_deref())
    }

    /// An input just opened: nothing of it heard yet.
    pub(super) fn input_opened(&mut self) {
        self.opened_at = Instant::now();
        (self.behind, self.audio_at, self.gaps) = (None, None, None);
        (self.gone, self.again) = (None, None);
    }
}

impl Default for Recording {
    fn default() -> Self {
        Self {
            input: Input::Microphone,
            devices_listed: true,
            device: None,
            unplugged: None,
            file_path: String::new(),
            quick_listen: false,
            listen_pending: false,
            input_fault: None,
            picker: None,
            check_pending: false,
            live_usb: None,
            capture: None,
            again: None,
            gone: None,
            opening_input: None,
            live: None,
            take_no: 0,
            source_label: String::new(),
            batch: None,
            listen_tap: None,
            anchor: None,
            opening: false,
            meter: input_meter::InputMeter::default(),
            hearing: Default::default(),
            clock: None,
            clock_track: None,
            timed_as: None,
            kept_live: Default::default(),
            jumps_seen: Vec::new(),
            rebuild_seen: RebuildSeen::default(),
            numbering_seen: Default::default(),
            all_inputs: false,
            opened_at: Instant::now(),
            behind: None,
            audio_at: None,
            gaps: None,
            due: Default::default(),
            polled_at: Instant::now(),
            counts: Default::default(),
            crashes: None,
        }
    }
}

impl TimegrapherApp {
    /// Whether a microphone is listening now, so the headphones icon,
    /// when on, is hearing it: the one rule for `tend_hearing` and the
    /// icon's hover (Hugh 115 on #2863).
    pub(super) fn mic_heard_now(&self) -> bool {
        self.running() && self.bench.session.mic()
    }

    /// Keep the microphone heard while the headphones icon is on and a
    /// microphone is listening (#2236); a failure goes to the status bar
    /// and turns the icon off. While Settings › Stations is open, the
    /// selected card's microphone is heard instead (#3258).
    pub(super) fn tend_hearing(&mut self) {
        let from = self.heard_from();
        let live = match from {
            Some(hearing::Heard::Bench(t)) if t == self.shown_at => {
                self.bench.recording.capture.as_ref()
            }
            Some(hearing::Heard::Bench(t)) => {
                let h = self.hidden_index(t);
                self.hidden[h].recording.capture.as_ref()
            }
            Some(hearing::Heard::Card(i)) => self.scopes.own(i),
            None => None,
        };
        let ears = &mut self.bench.recording.hearing;
        ears.hear_from(from);
        let failed = ears.tend(live);
        self.stands.pairing.mic_cards.append(&mut ears.cards);
        if let Some(e) = failed {
            self.error(format!("Can't hear the microphone: {e}"));
        }
    }

    /// What the headphones hear now: the selected station card's
    /// microphone while Settings › Stations is open (its bench's when its
    /// station listens, else the card's own listen), otherwise the bench
    /// on show's while it listens to a microphone.
    pub(super) fn heard_from(&self) -> Option<hearing::Heard> {
        let Some(i) = self.selected_card() else {
            return self
                .mic_heard_now()
                .then_some(hearing::Heard::Bench(self.shown_at));
        };
        let bench = (0..self.bench_count()).find(|&t| {
            let b = self.bench_at(t);
            b.listens_for(i) && b.running() && b.session.mic()
        });
        match bench {
            Some(t) => Some(hearing::Heard::Bench(t)),
            None => self.scope_listening(i).then_some(hearing::Heard::Card(i)),
        }
    }

    /// List the inputs, once, and keep the chosen one if it is still there,
    /// else take the first.
    pub(super) fn ensure_devices(&mut self) {
        if !self.bench.recording.devices_listed {
            self.rescan();
        }
    }

    /// Station `i`'s microphone, for whatever opens it, now: a take's
    /// bench or its card (#4116). By its USB port where it has one, which
    /// core looks up as it opens it, so its twin with its name never
    /// opens instead. The inputs are listed again first if a card has
    /// moved since, or if this one is only known by its name, so its card
    /// can say so; else they aren't, as the sound system can take a while.
    pub(super) fn mic_to_open(&mut self, i: usize) -> Option<String> {
        let mut mics = (0..self.stations.len()).filter_map(|j| self.station_mic(j));
        let moved = mics.any(|m| self.stands.pairing.mic_moved(m));
        if moved || (!self.bench.recording.devices_listed && self.mic_by_name(i)) {
            self.rescan();
        }
        let sure = self.stations[i].mic_sure;
        let mic = self.station_mic(i)?;
        Some(self.stands.pairing.mic_kept(mic, sure))
    }

    /// List the inputs again, after one is plugged in.
    pub(super) fn rescan(&mut self) {
        self.inputs_listed(inputs::list().unwrap_or_default());
    }

    /// The inputs `devices` listed, and the bench on one of them. A
    /// take's microphone is never changed under it, even if a listing
    /// leaves it out (Vernon 330).
    pub(super) fn inputs_listed(&mut self, devices: Vec<InputDevice>) {
        self.follow_inputs(devices);
        let capture = self.bench.recording.capture.as_ref();
        if capture.is_none_or(|c| c.is_file) {
            self.settle_input();
        }
    }

    /// The inputs `devices` listed. A station's microphone is the one
    /// where its own was plugged in, whatever it is called now: Linux
    /// gives a USB card's name to its twin when they are plugged in again
    /// in another order (#3220, #4116). With no twin, one moved to
    /// another port is found by its name.
    pub(super) fn follow_inputs(&mut self, devices: Vec<InputDevice>) {
        let ports: Vec<(String, String)> = (devices.iter())
            .map(|d| (d.id.clone(), inputs::kept_id(&d.id)))
            .collect();
        let stations: Vec<Option<String>> =
            self.stations_kept().into_iter().map(|s| s.mic).collect();
        let sure = |i: usize, m: &str| {
            let others = stations.iter().enumerate().filter(|&(j, _)| j != i);
            let others: Vec<&str> = others.filter_map(|(_, m)| m.as_deref()).collect();
            capture::kept_mic_sure(&devices, m, &others)
        };
        let sures: Vec<bool> = self.stations.iter().map(|s| s.mic_sure).collect();
        let pairing = &self.stands.pairing;
        // Each port one was surely followed from, and the port it is in now.
        let mut moved: Vec<(String, String)> = Vec::new();
        let mut follow = |i: usize, by_port: bool, mic: &mut String| {
            let kept = pairing.mic_kept(mic, by_port || sures[i]);
            let was = pairing.mic_kept(mic, true);
            let there = ports.iter().find(|(id, port)| *port == kept || *id == kept);
            match there {
                Some((id, _)) => mic.clone_from(id),
                // Its name is another's: gone, and kept by its place.
                None if ports.iter().any(|(id, _)| id == mic) && !sure(i, mic) => *mic = kept,
                None => {}
            }
            let now = ports.iter().find(|(id, _)| id == mic);
            let left = !ports.iter().any(|(_, port)| *port == was);
            if let Some((_, now)) = now.filter(|_| left && sure(i, mic)) {
                let went = (was, now.clone());
                if !moved.contains(&went) {
                    moved.push(went);
                }
            }
        };
        for (i, s) in self.stations.iter_mut().enumerate() {
            s.mic.iter_mut().for_each(|m| follow(i, false, m));
        }
        for b in std::iter::once(&mut self.bench).chain(&mut self.hidden) {
            let rec = &mut b.recording;
            rec.device
                .iter_mut()
                .for_each(|m| follow(b.station, false, m));
            if let Some((own, other)) = &mut rec.unplugged {
                follow(b.station, false, own);
                other.iter_mut().for_each(|m| follow(b.station, false, m));
            }
            rec.timed_as
                .iter_mut()
                .for_each(|m| follow(b.station, false, m));
            // The paused take's, so Resume knows it by its new name. Its
            // port is where it was heard, whatever its station keeps.
            if let Some(heard) = &mut rec.clock_track {
                heard
                    .id
                    .iter_mut()
                    .for_each(|m| follow(b.station, heard.port.is_some(), m));
                let now = ports.iter().find(|(id, _)| Some(id) == heard.id.as_ref());
                if let Some((_, port)) = now.filter(|(_, p)| capture::kept_by_port(p)) {
                    heard.port = Some(port.clone());
                }
            }
        }
        let p = &mut self.stands.pairing;
        // The card by its name: ALSA lists each by its number too, which
        // follows plug order.
        let named = capture::choices(&devices);
        for (id, port) in ports {
            if port != id && named.iter().any(|c| c.id == id) {
                p.mic_cards.insert(port.clone(), id.clone());
            }
            p.mic_ports.insert(id, port);
        }
        for on in [&mut self.agc_on, &mut self.usb_whine_on] {
            // The switches go with a microphone to its new port, and one
            // kept by a card's name (v1.2) is that card's from now on.
            for (was, now) in &moved {
                let own = on.contains(was);
                on.retain(|k| k != was && k != now);
                on.extend(own.then(|| now.clone()));
            }
            on.iter_mut().for_each(|k| *k = p.mic_kept(k, true));
        }
        self.devices = devices;
        self.bench.recording.devices_listed = true;
        self.name_paused();
    }

    /// Each paused take's microphone named as the menu names it now, for
    /// Resume to ask for (#4173).
    fn name_paused(&mut self) {
        let menu = capture::choices(&self.devices);
        for b in std::iter::once(&mut self.bench).chain(&mut self.hidden) {
            let heard = b.recording.clock_track.as_mut();
            if let Some(heard) = heard.filter(|h| !h.replaced(&self.devices)) {
                if let Some(c) = menu.iter().find(|c| Some(&c.id) == heard.id.as_ref()) {
                    heard.shown.clone_from(&c.label);
                }
            }
        }
    }

    /// The bench's microphone kept if it is listed, else the first no
    /// other station has (#1862), or still its own, gone, where there is
    /// none (#3456).
    fn settle_input(&mut self) {
        self.back_on_its_own();
        let there = self
            .bench
            .recording
            .device
            .as_ref()
            .is_some_and(|d| self.devices.iter().any(|x| &x.id == d));
        // A take's own tab has no microphone to keep or pick.
        if let Some(station) = self.shown_station().filter(|_| !there) {
            let free = self.first_free_mic(station);
            // One still opening, and gone, is let go.
            if free.is_some() || self.opening_input() {
                self.bench.recording.stand_in(free);
            }
        }
    }

    /// The station's own microphone, plugged in again, is the bench's
    /// again.
    fn back_on_its_own(&mut self) {
        let rec = &self.bench.recording;
        let own = (rec.away()).filter(|own| self.devices.iter().any(|d| d.id == *own));
        let Some(own) = own.map(str::to_string) else {
            return;
        };
        if !self.opening_input() {
            self.bench.recording.device = Some(own);
            self.bench.recording.unplugged = None;
        }
    }

    /// Open the bench's input again, gone silent or taken away, for the take
    /// to go on with (#4530): at once, then every
    /// [`capture::OPEN_AGAIN_EVERY_S`] while none comes. Off the frame, as the
    /// sound system can take a while; what is lost is a break by core's gap
    /// rule, as after a sleep.
    pub(super) fn open_silent_again(&mut self) {
        let n = self.bench.station + 1;
        let rec = &mut self.bench.recording;
        if let Some((began, away)) = &mut rec.again {
            if let Some(answer) = away.as_ref().and_then(Away::answer) {
                *away = None;
                match answer.and_then(|r| r) {
                    Ok(()) => applog::info(&format!("Station {n}: the input was opened again")),
                    Err(e) => {
                        applog::warn(&format!("Station {n}: the input didn't open again: {e}"))
                    }
                }
            }
            if away.is_some() || began.elapsed().as_secs_f64() < capture::OPEN_AGAIN_EVERY_S {
                return;
            }
        }
        let Some(stream) = rec.capture.as_ref().and_then(|c| c.stream.clone()) else {
            return;
        };
        let away = Away::run("open input again", move || stream.open_again());
        rec.again = Some((Instant::now(), Some(away)));
    }

    /// The input didn't open: why, kept for its row in Settings, and said.
    pub(super) fn input_failed(&mut self, e: &str) {
        let m = open_failure_words(e);
        self.bench.recording.input_fault = Some(m.clone());
        self.error(m);
    }
}

/// What the app says when an input won't open, for the system's reason
/// `e`.
pub(super) fn open_failure_words(e: &str) -> String {
    format!("Can't open the input. {}", capture::explain_error(e))
}

/// The system's reason for an input unplugged while it opens, as cpal
/// words it: the longest the app is given for an input that won't open,
/// so Set Up the Microphone's status line keeps room for it.
pub(super) const UNPLUGGED_REASON: &str =
    "The requested device is no longer available. For example, it has been unplugged.";

/// When live's first chunk read again took over, and why it was not
/// ([`LiveAnalyzer::template_switch_s`],
/// [`LiveAnalyzer::template_rebuild_given_up`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct RebuildSeen {
    pub(super) switch_s: Option<f64>,
    pub(super) given_up: Option<&'static str>,
}

impl RebuildSeen {
    /// As `live` has it now.
    pub(super) fn of(live: &LiveAnalyzer) -> Self {
        Self {
            switch_s: live.template_switch_s(),
            given_up: live.template_rebuild_given_up(),
        }
    }
}
