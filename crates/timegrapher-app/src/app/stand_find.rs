//! Find (#3030 S6b, for the pairing screen of #3220): each stand asked
//! wiggles in turn while every free microphone listens, and the
//! microphone that hears it loudest, by a clear margin, is the one on its
//! stand. Core listens and decides ([`timegrapher_core::stand::find_run`]);
//! this only says which microphones listen and which stands move, and
//! gives each stand's answer to the pairing screen, which pairs nothing
//! until the person presses Pair.
//!
//! A free microphone is a station's that isn't listening and has no
//! stand (or has the stand being checked), or one offered that no station
//! has. One stand moves at a time. Two stands heard loudest on one
//! microphone pair with neither.
//!
//! While it listens, each microphone's level is kept on a meter of its
//! own, as the station cards keep theirs, for the screen's Listening
//! strip (#3220).

use super::input_meter::InputMeter;
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use timegrapher_core::stand::find::Detail;
use timegrapher_core::stand::find_run::{self, Answer, FindFault};
use timegrapher_core::stand::pairing::StandId;

/// Which of the microphones (input ids, in order) hears a stand: core's
/// [`find_run::find_stand`], another in tests. It keeps each
/// microphone's level on its meter in [`Peaks`] as it hears, and ends
/// once the flag is set (the E-STOP).
type Finding = dyn Fn(&StandId, &[String], &Peaks, &Arc<AtomicBool>) -> Result<Answer, FindFault>
    + Send
    + Sync;

/// A test's own [`Finding`], which hears no stop.
#[cfg(test)]
pub(super) type Finder = fn(&StandId, &[String], &Peaks) -> Result<Answer, FindFault>;

/// Each microphone's meter while Find listens, in the order Find listens
/// on them.
pub(super) type Peaks = Arc<Mutex<Vec<InputMeter>>>;

/// Core's Find on this computer's microphones.
fn find_stand(
    id: &StandId,
    mics: &[String],
    peaks: &Peaks,
    stop: &Arc<AtomicBool>,
) -> Result<Answer, FindFault> {
    find_stand_with(id, mics, peaks, stop, |m| {
        recording::inputs::open_input(Some(m), None)
    })
}

/// Core's Find on the microphones `mics`, each opened by `open` and
/// heard on its own meter in `peaks`, in the same order. A meter belongs
/// to its microphone, so it carries on from one stand to the next.
pub(super) fn find_stand_with(
    id: &StandId,
    mics: &[String],
    peaks: &Peaks,
    stop: &Arc<AtomicBool>,
    open: impl Fn(&str) -> Result<capture::Capture, String>,
) -> Result<Answer, FindFault> {
    let refs: Vec<&str> = mics.iter().map(String::as_str).collect();
    find_run::find_stand(id, &refs, stop, |m| {
        let k = mics.iter().position(|x| x == m).unwrap_or(usize::MAX);
        Ok(metered(open(m)?, peaks.clone(), k))
    })
}

/// `c`, its sound passed on as it comes, each block heard by meter
/// `peaks[k]` on the way ([`InputMeter::hear`]).
pub(super) fn metered(mut c: capture::Capture, peaks: Peaks, k: usize) -> capture::Capture {
    let (tx, rx) = mpsc::sync_channel(capture::QUEUE_BLOCKS);
    let from = std::mem::replace(&mut c.rx, rx);
    std::thread::spawn(move || {
        for e in from {
            if let capture::Event::Audio(b) = &e {
                let mut p = peaks.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(m) = p.get_mut(k) {
                    m.hear(&b.samples);
                }
            }
            if tx.send(e).is_err() {
                return;
            }
        }
    });
    c
}

/// A microphone Find listens on: a station's, or one offered that no
/// station has, by its input id.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Mic {
    Station(usize),
    Free(String),
}

/// The microphones a Find left out, by name, each with why: told on the
/// tile of every stand it heard or couldn't tell (#3307, Hugh 205).
pub(super) type LeftOut = Vec<(String, String)>;

/// The line a tile shows for the microphones Find left out, and its hover
/// (each with why, in watchmaker words: [`capture::explain_error`]);
/// none when Find left none out (#3307, Hugh 205).
pub(super) fn left_out_line(left_out: &[(String, String)]) -> Option<(String, String)> {
    let names: Vec<&str> = left_out.iter().map(|(n, _)| n.as_str()).collect();
    let line = match names.as_slice() {
        [] => return None,
        [one] => format!("Left out {one}: it sent no sound."),
        many => format!("Left out {}: they sent no sound.", many.join(", ")),
    };
    let why = (left_out.iter())
        .map(|(n, w)| format!("{n}: {}", capture::explain_error(w)))
        .collect::<Vec<_>>()
        .join("\n");
    Some((line, why))
}

/// What Find made of one stand.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Heard {
    /// This microphone hears it, and no other stand was heard loudest there.
    On(Mic),
    CouldntTell,
    /// The stand or a microphone failed, in words for its tile.
    Fault(String),
}

/// Find: running, and the stand it is moving.
pub(crate) struct Finds {
    finder: Arc<Finding>,
    running: Option<Running>,
}

impl Default for Finds {
    fn default() -> Finds {
        Finds {
            finder: Arc::new(find_stand),
            running: None,
        }
    }
}

/// A Find running: the stands it moves, in turn; the microphones it
/// listens on, with their input ids when it began; and each stand's
/// answer as it comes.
struct Running {
    rx: Receiver<(usize, Result<Answer, FindFault>)>,
    stands: Vec<StandId>,
    mics: Vec<Mic>,
    ids: Vec<String>,
    /// Each microphone's name as Find began, for its words.
    names: Vec<String>,
    peaks: Peaks,
    got: Vec<Option<Result<Answer, FindFault>>>,
    /// Set by the E-STOP: the stand moving stops, and no other moves.
    stop: Arc<AtomicBool>,
}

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
            mics: Vec::new(),
            ids: Vec::new(),
            names: Vec::new(),
            peaks: Peaks::default(),
            got: Vec::new(),
            stop: Default::default(),
        };
        Finds {
            running: Some(running),
            ..Finds::default()
        }
    }

    /// The E-STOP (#3417): the stand Find is moving stops where it is,
    /// torque off, and no other moves. That stand, if Find was running.
    pub(super) fn e_stop(&mut self) -> Option<StandId> {
        let moving = self.moving().cloned();
        if let Some(run) = &self.running {
            run.stop.store(true, Ordering::SeqCst);
        }
        moving
    }

    /// Quitting: as the E-STOP, and Find is over. The flag its thread
    /// lets go of as it ends, its stand's torque off (#3587).
    pub(super) fn stop_to_quit(&mut self) -> Option<Weak<AtomicBool>> {
        self.e_stop();
        self.running.take().map(|run| Arc::downgrade(&run.stop))
    }

    /// Whether the E-STOP stopped the Find still ending.
    pub(super) fn stopping(&self) -> bool {
        (self.running.as_ref()).is_some_and(|r| r.stop.load(Ordering::SeqCst))
    }

    /// The stand Find is moving now, if it is running and not stopped.
    pub(super) fn moving(&self) -> Option<&StandId> {
        let run = self.running.as_ref().filter(|_| !self.stopping())?;
        let k = run.got.iter().take_while(|g| g.is_some()).count();
        run.stands.get(k)
    }

    /// Each microphone Find listens on, by name, with the peak its meter
    /// shows (dBFS), once it has heard any: empty while Find isn't
    /// running.
    pub(super) fn levels(&self) -> Vec<(String, Option<f64>)> {
        let Some(run) = self.running.as_ref() else {
            return Vec::new();
        };
        let peaks = run.peaks.lock().unwrap_or_else(PoisonError::into_inner);
        (run.names.iter().enumerate())
            .map(|(k, n)| {
                let m = peaks.get(k).filter(|m| m.level.samples > 0);
                (n.clone(), m.map(|m| m.level.peak_dbfs))
            })
            .collect()
    }

    /// Whether Find has moved stand `id` and heard it out, this run.
    pub(super) fn answered(&self, id: &StandId) -> bool {
        let Some(run) = self.running.as_ref() else {
            return false;
        };
        let k = run.stands.iter().position(|s| s == id);
        k.and_then(|k| run.got.get(k)).is_some_and(Option::is_some)
    }

    /// A test's own Find, which the E-STOP can stop.
    #[cfg(test)]
    pub(super) fn stoppable(
        finder: impl Fn(&StandId, &[String], &Peaks, &Arc<AtomicBool>) -> Result<Answer, FindFault>
            + Send
            + Sync
            + 'static,
    ) -> Finds {
        Finds {
            finder: Arc::new(finder),
            running: None,
        }
    }

    #[cfg(test)]
    pub(super) fn with(finder: Finder) -> Finds {
        Finds {
            finder: Arc::new(move |id, mics, peaks, _| finder(id, mics, peaks)),
            running: None,
        }
    }
}

impl TimegrapherApp {
    /// The microphones Find listens on for the stands `checking` (kept
    /// already, and being checked), with their input ids: each station's
    /// that is free, then each offered that no station has. A station in a
    /// Quick Listen counts as free: Find Pairs stops it first, as its sound
    /// goes without a question (Hugh 194). With `listening`, a watch's
    /// take counts too: pairing one stand with the one microphone moves
    /// nothing and listens on nothing.
    pub(super) fn find_mics(&self, checking: &[StandId], listening: bool) -> Vec<(Mic, String)> {
        let stations = (0..self.stations.len()).filter_map(|i| {
            let s = &self.stations[i];
            let free = s.stand.as_ref().is_none_or(|id| checking.contains(id));
            let mic = self.station_mic(i)?;
            (free && (listening || !self.station_taking(i)))
                .then(|| (Mic::Station(i), mic.to_string()))
        });
        let offered = (capture::choices(&self.bench.recording.devices).into_iter())
            .filter(|c| self.mic_held_by(&c.id, usize::MAX).is_none())
            .map(|c| (Mic::Free(c.id.clone()), c.id));
        stations.chain(offered).collect()
    }

    /// Whether station `i` is listening to a watch: a take Find never
    /// stops. A Quick Listen isn't one.
    pub(super) fn station_taking(&self, i: usize) -> bool {
        self.bench_of_station(i)
            .is_some_and(|b| b.running() && !b.recording.quick_listen)
    }

    /// Why no station may start to listen now, if it may not: Find has
    /// the free microphones open and moves their stands.
    pub(super) fn find_listens_why(&self) -> Option<String> {
        (self.stands.find.running()).then(|| "Wait for Find to finish".to_string())
    }

    /// Start Find on the stands `stands`, one after another on a thread of
    /// its own, listening on `mics`. Nothing to listen on, or Find or a
    /// look already running, starts nothing.
    pub(super) fn find_microphones(&mut self, stands: Vec<StandId>, mics: Vec<(Mic, String)>) {
        if self.look_refused().is_some() || stands.is_empty() || mics.is_empty() {
            return;
        }
        let (mics, ids): (Vec<Mic>, Vec<String>) = mics.into_iter().unzip();
        let names = mics.iter().map(|m| self.mic_name(m)).collect();
        applog::info(&format!(
            "find: {} stand(s), listening on {}",
            stands.len(),
            ids.join(", ")
        ));
        let (tx, rx) = mpsc::channel();
        let finder = Arc::clone(&self.stands.find.finder);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let asked = stands.clone();
        let heard_on = ids.clone();
        let peaks: Peaks = Arc::new(Mutex::new(
            ids.iter().map(|_| InputMeter::default()).collect(),
        ));
        let peaks2 = peaks.clone();
        std::thread::spawn(move || {
            for (k, id) in asked.iter().enumerate() {
                if stopped.load(Ordering::SeqCst)
                    || (tx.send((k, finder(id, &heard_on, &peaks2, &stopped)))).is_err()
                {
                    return;
                }
            }
        });
        self.stands.find.running = Some(Running {
            rx,
            got: vec![None; stands.len()],
            stands,
            mics,
            ids,
            names,
            peaks,
            stop,
        });
    }

    /// Take in each stand's answer as it comes; once every stand has
    /// answered, or the thread ended, give the answers to the pairing
    /// screen; none of them where the E-STOP stopped it (#3417).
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
        let stopped = self.stands.find.stopping();
        if let Some(run) = self.stands.find.running.take() {
            if stopped {
                return self.pairing_stopped();
            }
            let heard = self.found_microphones(&run);
            for (id, (h, left_out)) in run.stands.iter().zip(heard) {
                self.pairing_heard_without(id, h, left_out);
            }
        }
    }

    /// What Find made of each stand: the microphone that heard it, where
    /// no other stand was heard loudest there too and a station's is
    /// still that station's; and the microphones Find left out, by name,
    /// each with why (#3307).
    fn found_microphones(&self, run: &Running) -> Vec<(Heard, LeftOut)> {
        let names = &run.names;
        let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
        // A stand whose own station's microphone was left out can't be
        // checked: its tile says so (#3307).
        let own_dropped = |id: &StandId, found: &Answer| {
            (found.dropped.iter()).find_map(|(k, _)| match run.mics.get(*k) {
                Some(Mic::Station(i))
                    if self.stations.get(*i).and_then(|s| s.stand.as_ref()) == Some(id) =>
                {
                    Some(*k)
                }
                _ => None,
            })
        };
        let heard: Vec<Option<usize>> = (run.stands.iter().zip(&run.got))
            .map(|(id, g)| match g {
                Some(Ok(f)) if own_dropped(id, f).is_none() => f.finding.input(),
                _ => None,
            })
            .collect();
        let paired = find_run::one_each(&heard);
        let stand = |id: &StandId| id.detail();
        (run.stands.iter().zip(&run.got).zip(&paired))
            .map(|((id, got), pick)| {
                (
                    match got {
                        Some(Ok(found)) => {
                            for (k, detail) in &found.dropped {
                                let mic = names.get(*k).map_or("a microphone", String::as_str);
                                applog::info(&format!(
                                    "find {}: left out {mic}: {detail}",
                                    stand(id)
                                ));
                            }
                            let finding = &found.finding;
                            applog::info(&format!(
                                "find {}: {}",
                                stand(id),
                                Detail {
                                    finding,
                                    names: &name_refs
                                }
                            ));
                            match (
                                own_dropped(id, found),
                                pick.and_then(|m| Some((run.mics.get(m)?, run.ids.get(m)?))),
                            ) {
                                (Some(k), _) => Heard::Fault(format!(
                                    "Couldn't listen on {}'s microphone.",
                                    names.get(k).map_or("its station", String::as_str)
                                )),
                                // The station is still the one Find listened on,
                                // with the same microphone (Walter 218).
                                (None, Some((Mic::Station(i), mic))) if !self.still_on(*i, mic) => {
                                    Heard::Fault(format!(
                                        "{} changed while Find listened.",
                                        names[pick.unwrap_or(0)]
                                    ))
                                }
                                (None, Some((m, _))) => Heard::On(m.clone()),
                                (None, None) => Heard::CouldntTell,
                            }
                        }
                        Some(Err(FindFault::Wiggle(e))) => {
                            applog::info(&format!(
                                "find {}: wiggle failed: {}",
                                stand(id),
                                e.detail
                            ));
                            Heard::Fault(format!(
                                "Couldn't wiggle: {}.",
                                e.words.trim_end_matches('.')
                            ))
                        }
                        Some(Err(FindFault::Listen { input, detail })) => {
                            let mic = names.get(*input).map_or("a microphone", String::as_str);
                            applog::info(&format!("find {}: {mic}: {detail}", stand(id)));
                            match run.mics.get(*input) {
                                Some(Mic::Station(_)) => {
                                    Heard::Fault(format!("Couldn't listen on {mic}'s microphone."))
                                }
                                _ => Heard::Fault(format!("Couldn't listen on {mic}.")),
                            }
                        }
                        None => Heard::Fault("Find stopped before this stand moved.".into()),
                    },
                    Self::left_out(run, got),
                )
            })
            .collect()
    }

    /// The microphones Find left out for answer `got`, by name, each with
    /// why. A station's is its microphone, as the fault line names it,
    /// never the station (Hugh 205).
    fn left_out(run: &Running, got: &Option<Result<Answer, FindFault>>) -> LeftOut {
        let Some(Ok(found)) = got else {
            return Vec::new();
        };
        (found.dropped.iter())
            .map(|(k, why)| {
                let mic = run.names.get(*k).map_or("a microphone", String::as_str);
                let mic = match run.mics.get(*k) {
                    Some(Mic::Station(_)) => format!("{mic}'s microphone"),
                    _ => mic.to_string(),
                };
                (mic, why.clone())
            })
            .collect()
    }

    /// A microphone Find listens on, named as the person knows it: its
    /// station's name, or as the menu offers it.
    pub(super) fn mic_name(&self, m: &Mic) -> String {
        match m {
            Mic::Station(i) if *i < self.stations.len() => self.station_title(*i),
            Mic::Station(_) => "a station".into(),
            Mic::Free(id) => (self.input_choices().into_iter())
                .find(|c| c.id == *id)
                .map_or_else(|| id.clone(), |c| c.label),
        }
    }

    /// Whether station `station` is still there, on microphone `mic`, as
    /// when Find began.
    fn still_on(&self, station: usize, mic: &str) -> bool {
        station < self.stations.len() && self.station_mic(station) == Some(mic)
    }
}

#[cfg(test)]
#[path = "stand_find_tests.rs"]
pub(super) mod tests;
