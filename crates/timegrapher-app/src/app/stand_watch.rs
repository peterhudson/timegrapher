//! Whether the station's stand is still what the Current Position card
//! says, looked at now and then (#3656, #3658): one plugged in since the
//! app started is found, one unplugged while a test plan waits for its next
//! step is noticed (#3863), and while its bench listens with nothing holding
//! the stand open, one read away from the card's position is lost from its
//! last good read on ([`super::not_known`]). A test, run or plan step that
//! turns the stand reads it by its own rules.

use super::*;
use position_card::StandDoing;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};
use timegrapher_core::stand::pairing::{FoundStand, StandId, LIST_EVERY_S};
use timegrapher_core::stand::turn::REST_READ_EVERY;

/// The look and the read under way for one bench's stand, and when each
/// was last begun.
#[derive(Default)]
pub(super) struct StandWatch {
    looked: Option<Instant>,
    look: Option<(StandId, Receiver<Vec<FoundStand>>)>,
    pub(super) read_at: Option<Instant>,
    read: Option<Read>,
    /// The last second of the take's sound at which the stand was known to
    /// be where the card says; none while anything turns or holds it.
    good: Option<f64>,
}

impl StandWatch {
    /// Known at `good` alone, and read afresh: before a turn, a pick or a
    /// stop, what was read says nothing now.
    fn afresh(&mut self, good: Option<f64>) {
        (self.read, self.good, self.read_at) = (None, good, None);
    }
}

/// A read of the stand under way: what was asked, and the second of the
/// take's sound at the ask.
struct Read {
    of: (StandId, Position),
    heard: f64,
    answer: Receiver<Result<bool, String>>,
}

/// `job` on a thread of its own, or in tests at once, as what stands in
/// for a stand there is the test thread's own.
pub(super) fn aside<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let run = move || {
        let _ = tx.send(job());
    };
    if cfg!(test) {
        run();
    } else {
        let _ = std::thread::Builder::new()
            .name("stand watch".into())
            .spawn(run);
    }
    rx
}

/// Whether stand `id` still holds the watch at `p`.
#[cfg(not(test))]
fn still_at(id: &StandId, p: Position) -> Result<bool, String> {
    use timegrapher_core::{stand::turn::Turner, stop::Stop};
    Turner::still_at(id, &Stop::Position(p.core()))
}

#[cfg(test)]
use tests::still_at;

/// Whether `every` has gone by since `last`, or it never was.
pub(super) fn due(last: Option<Instant>, every: Duration) -> bool {
    last.is_none_or(|t| t.elapsed() >= every)
}

impl TimegrapherApp {
    /// Each frame of each bench.
    pub(super) fn follow_stand_watch(&mut self) {
        let Some(id) = self.station().stand.clone() else {
            // One picked while listening is known from then at the earliest.
            return self.bench.test.stand_watch.afresh(None);
        };
        self.look_for_stand(&id);
        self.read_held_stand(id);
    }

    /// Stand `id`, not connected when last listed, is found once it is
    /// plugged in: nobody knows then where it is (#3656). One connected is
    /// listed only while a test plan waits for its next step, which it
    /// turns the watch for, or once Details couldn't read it with no test
    /// on (#3661), and is not connected once it is gone (#3863).
    fn look_for_stand(&mut self, id: &StandId) {
        let connected = self.found_stand(id).is_some();
        let unread = self.position_editable() && self.stand_details_failed();
        let wanted = !connected || self.plan_awaits_step() || unread;
        if !self.stands_known() || !wanted {
            self.bench.test.stand_watch.look = None;
            return;
        }
        let every = Duration::from_secs_f64(LIST_EVERY_S);
        let watch = &mut self.bench.test.stand_watch;
        if watch.look.is_none() && due(watch.looked, every) {
            watch.looked = Some(Instant::now());
            let (lister, of) = (self.stands.lister, id.clone());
            let rx = aside(move || lister(std::slice::from_ref(&of)));
            watch.look = Some((id.clone(), rx));
        }
        let Some((of, rx)) = watch.look.take() else {
            return;
        };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => watch.look = Some((of, rx)),
            Ok(listed) if of == *id && listed.iter().any(|s| s.id == of) != connected => {
                self.stand_listed(id, &listed);
                if connected {
                    applog::warn("the stand was unplugged");
                } else {
                    applog::info("a stand not connected before is plugged in");
                    self.stand_motion(id).set_lost(true);
                }
            }
            _ => {}
        }
    }

    /// A new take starts, its stand held where the card says until a read
    /// says otherwise, which masks it from its start.
    pub(super) fn stand_watch_starts(&mut self) {
        self.bench.test.stand_watch.afresh(Some(0.0));
    }

    /// Stand `id`, held by nothing while its bench listens in the card's
    /// position, is read now and then: one no longer there is lost, and
    /// what was heard since its last good read is masked (#3658).
    fn read_held_stand(&mut self, id: StandId) {
        let held = self.position_editable() && self.stand_doing() == Some(StandDoing::Held);
        // Set Up or Find on any stand only puts the reads off: a knock
        // meanwhile is masked from the last good one (Norm 262 on #3658).
        let paused = self.stands.setup.is_some() || self.stands.find.running();
        let now = self.heard_now().unwrap_or(0.0);
        let of = (id, self.shown_position());
        let (running, watch) = (self.running(), &mut self.bench.test.stand_watch);
        if !held {
            return watch.afresh(None);
        }
        if !running {
            return;
        }
        let good = *watch.good.get_or_insert(now);
        if watch.read.is_none() && !paused && due(watch.read_at, REST_READ_EVERY) {
            watch.read_at = Some(Instant::now());
            let (id, p) = of.clone();
            watch.read = Some(Read {
                of,
                heard: now,
                answer: aside(move || still_at(&id, p)),
            });
        }
        let Some(read) = watch.read.take() else {
            return;
        };
        match read.answer.try_recv() {
            Err(TryRecvError::Empty) => watch.read = Some(read),
            Ok(Ok(true)) => watch.good = Some(read.heard),
            Ok(Ok(false)) => {
                applog::warn(&format!(
                    "the stand no longer holds the watch in {}",
                    read.of.1.code()
                ));
                self.stand_motion(&read.of.0).set_lost(true);
                self.not_known_from(good);
            }
            // Not read: nothing is known against it.
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {}
        }
    }
}

#[cfg(test)]
#[path = "stand_watch_tests.rs"]
mod tests;
