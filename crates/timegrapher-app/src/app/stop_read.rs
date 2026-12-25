//! A take just stopped, read as opening its saved take reads it (#2151,
//! Norm's ruling B): at Stop, the sound kept so far is read whole on a
//! thread of its own, with the session file a save would write, by core's
//! `TakeContext::open` as an open reads it. Until it is read, the reading
//! cards show the open's own Analysing wait (Hugh); then the cards, their
//! sparklines, the whole take and, in the background, the charts' run
//! (#3693) read that reading, and nothing else on show is read again
//! (Gordon). Listening again, or anything that ends
//! the paused take, drops it. Once the take is saved, the beats it read
//! are kept in core's beat cache as the saved copy's, so opening the copy
//! straight after finds them rather than reading its sound again (#2167).
//! A beat rate set while stopped reads the sound again at that rate, and
//! what it reads is put in the live engine too, whose beats at the old
//! rate went (#3692): the strip shows them until listening goes on.
//! Another escapement reads the sound again too.
//! Steadiness and Distributions read its beats, and with the strip its
//! clock, at the session's times ([`InSession`], #3728, #3781).
//! While it reads, the session keeps its own copy of every hour it reads,
//! none let go to the take kept in a watch until it is done (#2779). Once
//! they have gone there, a later read is of that take (#3799), and waits
//! while the Watches folder it is in moves.

use super::*;
use crate::app::take_io::{
    manifest_masks, manifest_positions, open_in_background, OpenInputs, Opened,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use timegrapher_core::beat_cache::{self, Unkept};

/// The take just stopped being read whole, then read.
pub(in crate::app) struct StopRead {
    rx: std::sync::mpsc::Receiver<Result<Option<Opened>, String>>,
    /// Seconds of sound read so far.
    pub(in crate::app) progress: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    /// The sound kept at the Stop, seconds: what it reads.
    pub(in crate::app) duration_s: f64,
    pub(in crate::app) started: Instant,
    /// What the wait calls the take.
    pub(in crate::app) label: String,
    /// The folder its sound is read from.
    dir: PathBuf,
    /// The read waits for that folder's move to end before it starts.
    held: bool,
    /// The beat rate set it is read at, or Auto.
    bph: Option<u32>,
    /// The escapement its beats are found for.
    escapement: timegrapher_core::escapement::Escapement,
    /// The take read, once it is.
    read: Option<Box<StoppedTake>>,
}

impl Drop for StopRead {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}

/// A stopped take as opening its saved take reads it: its engine on the
/// saved take's clock and breaks, in the saved sound's own time.
pub(in crate::app) struct StoppedTake {
    pub(in crate::app) live: LiveAnalyzer,
    inputs: OpenInputs,
    pub(in crate::app) clock: Option<timegrapher_core::clock::ClockFit>,
    /// Where the clock came from, in core's words.
    pub(in crate::app) clock_source: Option<String>,
    /// Its USB lines, when core keeps them out of its clock (#2298).
    pub(in crate::app) usb_not_used: Option<timegrapher_core::usbclock::UsbClock>,
    pub(in crate::app) breaks: Vec<timegrapher_core::breaks::Break>,
    pub(in crate::app) unlisted: Option<timegrapher_core::breaks::Unlisted>,
    /// The beats as the sound gave them, which core kept no copy of while
    /// the take was unsaved: kept as its saved copy's once there is one.
    unkept: Option<Arc<Unkept>>,
    /// The saved copy they were last kept for.
    kept_for: Option<PathBuf>,
    /// Itself at the session's times, for the settings of `Revision`.
    in_session: Option<(Revision, InSession)>,
}

/// The stopped take's beats and clock at the session's times, which run on
/// through a pause, for the panes drawn on them.
struct InSession {
    /// None where the session never paused: the sound's times are its own.
    live: Option<LiveAnalyzer>,
    /// With a pause its rate alone, where it corrects: the session's times
    /// hold the gap, and the clock's own map would add it again.
    clock: Option<timegrapher_core::clock::ClockFit>,
}

impl TimegrapherApp {
    /// Read the take just stopped as its saved take opens (see the
    /// module): its sound kept so far, with the session file a save would
    /// write now. None where it keeps no sound, or core can't read it so;
    /// the cards then read the live engine as before.
    pub(in crate::app) fn start_stop_read(&mut self) {
        self.bench.results.bg.stop_read = None;
        if !self.bench.session.paused() {
            return;
        }
        let Some(r) = self
            .bench
            .session
            .recorder
            .as_ref()
            .filter(|r| r.keeps_sound())
        else {
            return;
        };
        // Stopped before any sound was written: nothing to read, and
        // nothing wrong (#3060).
        if r.segment_paths().is_empty() {
            return;
        }
        // Read from the session's folder, so none of its hours goes from
        // there until this read is done (#2779). An hour kept in the saved
        // take alone (#2040) is no longer there: the saved take is read
        // where it holds all the sound (#3799). One that no longer holds
        // this take's hours is not read: it may be another take put in its
        // place (#2650). Nor is the session's folder, which lacks them: the
        // rest, read alone, would be timed from 0:00 (#4112). The cards
        // say so; but while a move has them on their way, it waits for its
        // end. A kept take listened to again since, as a guided test's last
        // position measured again is (#3012), is whole in neither too: the
        // cards read the live engine then, on the clock its clock log gives
        // (`live_usb::heard_clock`, #3895).
        let duration_s = r.duration_s();
        let reachable = r.hours_reachable();
        let here = reachable && r.segment_paths().iter().all(|p| p.starts_with(r.dir()));
        let session = r.dir().to_path_buf();
        let saved = (self.bench.session.saved_copy())
            .filter(|(through_s, _)| *through_s == duration_s)
            .map(|(_, take)| take.to_path_buf())
            .filter(|_| !here)
            .filter(|take| reachable || self.moving_holds(take));
        let hold = Arc::new(());
        let dir = match saved {
            Some(take) => take,
            None if here => {
                if let Some(r) = self.bench.session.recorder.as_mut() {
                    r.hold_hours_for(&hold);
                }
                session
            }
            None if !reachable => {
                return self.stop_read_failed("the take no longer holds its earlier part")
            }
            None => return,
        };
        let label = match self.bench.session.saved_to() {
            Some(p) => capture_label(p),
            None => "the take".to_string(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = Arc::new(AtomicU64::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let mut read = StopRead {
            rx,
            progress: progress.clone(),
            cancel: cancel.clone(),
            duration_s,
            started: Instant::now(),
            label,
            held: self.moving_holds(&dir),
            dir: dir.clone(),
            bph: None,
            escapement: Default::default(),
            read: None,
        };
        if read.held {
            // Started again from `poll_stop_read` once the move ends.
            self.bench.results.bg.stop_read = Some(read);
            return;
        }
        let m = self.take_manifest();
        let entries = m.recordings.clone();
        let opening = match take_entry(&dir, Some(&(m, entries))) {
            Ok(o) => o,
            Err(e) => return self.stop_read_failed(&e.to_string()),
        };
        let inputs = self.stopped_inputs(&opening.1, duration_s);
        (read.bph, read.escapement) = (inputs.bph, inputs.escapement);
        let settings = self.entry_settings(&opening.1);
        let (read_tx, read_rx) = std::sync::mpsc::channel();
        open_in_background(opening, settings, read_tx, progress, cancel, None, inputs);
        // The hours go once the read's thread is done, whether or not the
        // window has taken in what it read yet.
        let _ = std::thread::Builder::new()
            .name("stop read".into())
            .spawn(move || {
                for read in read_rx {
                    let _ = tx.send(read);
                }
                drop(hold);
            });
        self.bench.results.bg.stop_read = Some(read);
    }

    /// What the take just stopped, `length_s` long with the session file
    /// `m`, is read on, as opening its saved take gives it.
    fn stopped_inputs(&self, m: &Manifest, length_s: f64) -> OpenInputs {
        let settles = self.cycle_settles_kept();
        let window = OpenInputs {
            changes: settles.iter().map(|s| s.0).collect(),
            settles,
            ..self.open_inputs(&[], &[])
        };
        ready_engine_inputs(window, m, length_s)
    }

    /// Whether the read of the take just stopped still holds: the take
    /// paused with the sound it read.
    fn stop_read_holds(&self) -> bool {
        self.bench.session.paused()
            && self.bench.results.bg.stop_read.as_ref().is_some_and(|s| {
                self.bench
                    .session
                    .recorder
                    .as_ref()
                    .is_some_and(|r| r.duration_s() == s.duration_s)
            })
    }

    /// Take in the read of the take just stopped once it is done; drop it
    /// once it no longer holds. On the window's frame.
    pub(in crate::app) fn poll_stop_read(&mut self) {
        if self.bench.results.bg.stop_read.is_none() {
            return;
        }
        if !self.stop_read_holds() {
            let dropped = self.bench.results.bg.stop_read.take();
            if dropped.is_some_and(|s| s.read.is_some()) {
                self.bench.take.rev.clock += 1;
                self.read_run_again();
            }
            return;
        }
        let waits = (self.bench.results.bg.stop_read.as_ref()).filter(|s| s.held);
        if let Some(dir) = waits.map(|s| s.dir.clone()) {
            if !self.moving_holds(&dir) {
                self.start_stop_read();
            }
            return;
        }
        let length_s = self
            .bench
            .results
            .bg
            .stop_read
            .as_ref()
            .map_or(0.0, |s| s.duration_s);
        let now = self.stopped_inputs(&self.take_manifest(), length_s);
        let Some(s) = self.bench.results.bg.stop_read.as_mut() else {
            return;
        };
        if s.escapement != now.escapement {
            // Its beats are found for the escapement, as an opened take's
            // are (`keep_escapement`).
            return self.start_stop_read();
        }
        if s.bph != now.bph {
            // Another beat rate set while stopped: the sound is read again
            // at it, unless its beats stand under it.
            s.bph = now.bph;
            if !(s.read.as_mut()).is_some_and(|t| t.live.set_bph(now.bph)) {
                return self.start_stop_read();
            }
        }
        if let Some(t) = s.read.as_mut() {
            // A setting, a mask or a position changed while stopped, as an
            // opened take's engine takes it.
            t.retune(now);
            t.keep_for(self.bench.session.saved_copy(), length_s, beat_cache::dir());
            self.put_stop_read_in_live();
            self.put_in_session();
            return;
        }
        let done = match s.rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("it stopped part way".into()),
        };
        match done {
            Ok(Some(o)) => {
                // On what changed while it was read, before anything uses it.
                let mut read = StoppedTake::of(o);
                read.retune(now);
                s.read = Some(Box::new(read));
                // What was read of live's beats, on its clock, goes.
                self.bench.take.rev.clock += 1;
                self.put_in_session();
                self.read_run_again();
                self.reread_ended_test();
            }
            Ok(None) => self.bench.results.bg.stop_read = None,
            Err(e) => {
                self.bench.results.bg.stop_read = None;
                self.stop_read_failed(&e);
            }
        }
    }

    /// The live engine lost its beats to a beat rate set while stopped:
    /// those the take was read at it with, on the live engine's clock. One
    /// that heard no watch keeps the faint peaks it shows (Vernon on
    /// #3764).
    fn put_stop_read_in_live(&mut self) {
        let read = (self.bench.results.bg.stop_read.as_ref()).and_then(|s| s.read.as_deref());
        let (Some(read), Some(live)) = (read, self.bench.recording.live.as_mut()) else {
            return;
        };
        let shows = !live.beats().is_empty() || !live.candidates().is_empty();
        if shows || read.live.beats().is_empty() {
            return;
        }
        let session = &self.bench.session;
        live.put_read(&read.live, |t| session.elapsed_of(t).unwrap_or(t));
    }

    /// The stopped take's beats and clock put at the session's times, for
    /// the take's settings, masks and positions now.
    fn put_in_session(&mut self) {
        let rev = self.bench.take.rev;
        let read = (self.bench.results.bg.stop_read.as_mut()).and_then(|s| s.read.as_mut());
        let (Some(read), Some(live)) = (read, self.bench.recording.live.as_ref()) else {
            return;
        };
        if read.in_session.as_ref().is_some_and(|(at, _)| *at == rev) {
            return;
        }
        let session = &self.bench.session;
        let at = |t: f64| session.elapsed_of(t).unwrap_or(t);
        let length_s = read.live.duration_s();
        let now = if at(length_s) == length_s {
            InSession {
                live: None,
                clock: read.clock.clone(),
            }
        } else {
            let mut moved = live.clone();
            moved.put_read(&read.live, at);
            InSession {
                clock: Self::rate_clock(&read.clock)
                    .and_then(|c| reading_clock(None, false, Some(c.ppm), moved.duration_s())),
                live: Some(moved),
            }
        };
        read.in_session = Some((rev, now));
    }

    /// The engine whose beats Steadiness and Distributions read, at the
    /// session's times: the stopped take's as its saved take opens, once
    /// read (#3728), else the one on show.
    pub(in crate::app) fn engine_shown(&self) -> Option<&LiveAnalyzer> {
        let stopped = self.stopped_take().and_then(|s| {
            let (_, now) = s.in_session.as_ref()?;
            Some(now.live.as_ref().unwrap_or(&s.live))
        });
        stopped.or(self.bench.recording.live.as_ref())
    }

    /// The clock of the take on show at the session's times: just stopped,
    /// the one its saved take opens on (#3781).
    pub(in crate::app) fn clock_shown(&self) -> &Option<timegrapher_core::clock::ClockFit> {
        match self.stopped_take().and_then(|s| s.in_session.as_ref()) {
            Some((_, now)) => &now.clock,
            None => &self.bench.take.take_clock,
        }
    }

    /// [`Self::clock_shown`] where it corrects: its mapping, which may drift
    /// over the take.
    pub(in crate::app) fn take_rate_clock(&self) -> Option<&timegrapher_core::clock::ClockFit> {
        Self::rate_clock(self.clock_shown())
    }

    /// The take just stopped, read as its saved take opens, once read.
    pub(in crate::app) fn stopped_take(&self) -> Option<&StoppedTake> {
        self.stop_read_holds()
            .then(|| self.bench.results.bg.stop_read.as_ref()?.read.as_deref())
            .flatten()
    }

    /// The engine the readings are of: the take just stopped as its saved
    /// take opens, once read, in the saved sound's time; else the one on
    /// show.
    pub(in crate::app) fn engine_read(&self) -> Option<&LiveAnalyzer> {
        self.stopped_take()
            .map(|s| &s.live)
            .or(self.bench.recording.live.as_ref())
    }

    /// The take just stopped couldn't be read whole, for `e`: the cards
    /// read the live engine, as before, and say so (Hugh on #2164). When
    /// listening stopped because the input failed, why it stopped is the
    /// fact to keep on show, and this goes to the log only (#2379).
    fn stop_read_failed(&mut self, e: &str) {
        let m = format!(
            "The take stopped couldn't be analysed whole\nThe cards show the figures heard \
             while listening ({e}). Saved and opened again, the take may read \
             differently."
        );
        if self.bench.recording.input_fault.is_some() {
            applog::warn(&m);
        } else {
            self.error(m);
        }
    }

    /// Keep the take just stopped's beats in the beat cache `cache` as
    /// its saved copy's, as the window does once it is saved; waits for
    /// them to be kept. Whether a keep was started.
    #[cfg(test)]
    pub(in crate::app) fn keep_stop_read_in(&mut self, cache: &Path) -> bool {
        let Some(s) = self.bench.results.bg.stop_read.as_mut() else {
            return false;
        };
        let (length_s, saved) = (s.duration_s, self.bench.session.saved_copy());
        let t = s.read.as_mut();
        match t.and_then(|t| t.keep_for(saved, length_s, Some(cache.into()))) {
            Some(keeping) => keeping.join().is_ok(),
            None => false,
        }
    }

    /// A Stop read that stops part way, as one that fails does.
    #[cfg(test)]
    pub(in crate::app) fn break_stop_read(&mut self) {
        if let Some(s) = self.bench.results.bg.stop_read.as_mut() {
            s.rx = std::sync::mpsc::channel().1;
        }
    }

    /// Whether the take just stopped is being read from the saved take
    /// `take` (#3799): its sound is open.
    pub(in crate::app) fn stop_reading_under(&self, take: &Path) -> bool {
        self.stop_read_waits()
            .is_some_and(|s| s.dir.starts_with(take))
    }

    /// Whether the read of the take just stopped waits for its folder's move.
    pub(in crate::app) fn stop_read_held(&self) -> bool {
        (self.bench.results.bg.stop_read.as_ref()).is_some_and(|s| s.held)
    }

    /// Whether the take just stopped has beats still to come: not yet read
    /// again at the beat rate set, or read and not yet in the live engine,
    /// which [`Self::poll_stop_read`] does on a later frame.
    pub(in crate::app) fn stop_read_to_come(&self) -> bool {
        let Some(s) = self.bench.results.bg.stop_read.as_ref() else {
            return false;
        };
        let live = self.bench.recording.live.as_ref();
        let none_yet = live.is_none_or(|l| l.beats().is_empty());
        (s.read.as_ref()).is_none_or(|r| none_yet && !r.live.beats().is_empty())
    }

    /// The take just stopped, still being read: the cards wait for it.
    pub(in crate::app) fn stop_read_waits(&self) -> Option<&StopRead> {
        self.bench
            .results
            .bg
            .stop_read
            .as_ref()
            .filter(|s| s.read.is_none() && self.stop_read_holds())
    }
}

impl StoppedTake {
    fn of(o: Opened) -> Self {
        let Opened {
            live,
            inputs,
            clock,
            clock_source,
            usb_not_used,
            breaks,
            unlisted,
            unkept,
            ..
        } = o;
        StoppedTake {
            live,
            inputs,
            clock,
            clock_source,
            usb_not_used,
            breaks,
            unlisted,
            unkept: unkept.map(Arc::new),
            kept_for: None,
            in_session: None,
        }
    }

    /// Keep the beats read in the beat cache `cache` as those of the copy
    /// `saved` (seconds of sound it holds, and where it is), once it holds
    /// all `length_s` read: core checks it holds that same sound
    /// ([`Unkept::keep_as`]). Once for each place the copy is in, so one
    /// moved under a watch is kept again there. Off the window's thread:
    /// a long take's copy takes a moment to write.
    fn keep_for(
        &mut self,
        saved: Option<(f64, &Path)>,
        length_s: f64,
        cache: Option<PathBuf>,
    ) -> Option<std::thread::JoinHandle<()>> {
        let (cache, (through_s, to)) = (cache?, saved?);
        if through_s != length_s || self.kept_for.as_deref() == Some(to) {
            return None;
        }
        let unkept = self.unkept.clone()?;
        self.kept_for = Some(to.to_path_buf());
        let to = to.to_path_buf();
        std::thread::Builder::new()
            .name("keeping beats".into())
            .spawn(move || {
                // A copy that can't be kept only costs the next open its time.
                if let Err(e) = keep_saved(&cache, &to, &unkept) {
                    applog::warn(&format!(
                        "The beats read at Stop weren't kept for {}: {e}",
                        to.display()
                    ));
                }
            })
            .ok()
    }

    /// What is masked, in the saved sound's time.
    pub(in crate::app) fn masked(&self) -> &[(f64, f64)] {
        &self.inputs.masked
    }

    /// Bring the engine to `now`, as an opened take's takes a change.
    fn retune(&mut self, now: OpenInputs) {
        if now != self.inputs {
            crate::app::take_io::retune(&mut self.live, &self.inputs, &now, &self.breaks);
            self.inputs = now;
        }
    }
}

/// Keep `unkept` in the beat cache `cache` as the beats of the saved take
/// at `take`, read as opening it reads them. Whether they were.
fn keep_saved(cache: &Path, take: &Path, unkept: &Unkept) -> Result<bool, String> {
    let (base, m) = take_entry(take, None)?;
    let files = timegrapher_core::take_context::TakeContext::sound_read(&base, &m)?;
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    unkept.keep_as(cache, &paths).map_err(|e| e.to_string())
}

/// `window`'s settings with the positions, settles and masks the session
/// file `m` gives a take `length_s` long, as opening it reads them.
fn ready_engine_inputs(window: OpenInputs, m: &Manifest, length_s: f64) -> OpenInputs {
    let entries = &m.recordings;
    let (stretches, settles) = manifest_positions(m, entries, Some(length_s), None);
    OpenInputs {
        masked: manifest_masks(entries, None),
        changes: (stretches.iter().map(|s| s.0))
            .chain(window.changes)
            .collect(),
        settles: [settles, window.settles].concat(),
        ..window
    }
}

#[cfg(test)]
impl TimegrapherApp {
    /// `engine` in place of the stopped take's, on its clock: a run of
    /// hours without its sound. The live engine keeps its own beats.
    pub(in crate::app) fn long_engine(&mut self, engine: LiveAnalyzer) {
        let read = self.bench.results.bg.stop_read.as_mut().unwrap();
        read.read.as_mut().unwrap().live = engine;
    }
}
