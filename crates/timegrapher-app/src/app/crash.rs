//! A crash in the work of one station while it listens: its take goes on
//! with a break there, the other stations never notice, and the app says
//! so (#3755).

use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use timegrapher_core::breaks::Live;

impl TimegrapherApp {
    /// Run `work` for the bench as it is now, through a crash in it: None
    /// when it crashed. The sound is kept before it is read, and what core's
    /// gap rule let through waits for the next block, so none is lost; what
    /// was being read is let go, as at a break. Called inside
    /// [`Self::with_bench`], which puts the bench back after it.
    pub(super) fn through_crash<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> Option<R> {
        // Three in a row, each within a minute of the last, end the station's
        // recording, and its turns until a minute later or its next take:
        // going on would crash again and again.
        let lately = |c: &(u32, Instant)| c.1.elapsed() < Duration::from_secs(60);
        let crashed_out =
            |a: &Self| (a.bench.recording.crashes).is_some_and(|c| c.0 >= 3 && lately(&c));
        if crashed_out(self) && !self.running() {
            return None;
        }
        // The panic hook writes the crash record ([`applog::init`]).
        if let Ok(r) = catch_unwind(AssertUnwindSafe(|| work(self))) {
            return Some(r);
        }
        let row = (self.bench.recording.crashes)
            .filter(lately)
            .map_or(0, |(n, _)| n);
        self.bench.recording.crashes = Some((row + 1, Instant::now()));
        let on = self.station_title(self.bench.station);
        let at = e_stop::local_now();
        let records = self.running() && self.bench.session.mic();
        let goes_on = records
            && !crashed_out(self)
            && catch_unwind(AssertUnwindSafe(|| self.take_live(Live::Cut)))
                .is_ok_and(|r| r.is_ok());
        if goes_on {
            self.error(format!(
                "{on} still records after a crash at {at}, with a break in its take there."
            ));
        } else if records {
            self.recording_failed(format!("part of the app kept crashing on {on} at {at}"));
        } else {
            // A recording playing stops.
            self.release_capture();
            self.error(format!("Part of the app crashed on {on} at {at}."));
        }
        None
    }

    /// Take in all that is due as listening ends: a crash in reading one
    /// block leaves a break there, and those behind it are still written
    /// (#4097). Each crash has its block off the list, so this ends. Only a
    /// microphone's sound waits here: a recording's blocks are read as they
    /// come, and a crash in one stops it ([`Self::through_crash`]).
    pub(super) fn take_all_due(&mut self) -> Result<(), CaptureFailure> {
        let mut crashed = false;
        let taken = loop {
            if let Ok(r) = catch_unwind(AssertUnwindSafe(|| self.take_due())) {
                break r;
            }
            crashed = true;
            let _ = catch_unwind(AssertUnwindSafe(|| self.take_live(Live::Cut)));
        };
        if crashed {
            // Not lost under the note of the save this Stop makes.
            self.stand_error(format!(
                "Part of the app crashed on {} at {}. Nothing heard is lost, but the take has a \
                 break there.",
                self.station_title(self.bench.station),
                e_stop::local_now()
            ));
        }
        taken
    }

    /// The listening thread crashed outside a bench's turn, and ended.
    pub(crate) fn pump_ended(&mut self) {
        self.pump_fault = Some("crashed".into());
        self.error(format!(
            "Recording stops while the window is hidden or the screen is locked: part of the app \
             crashed at {}. Restart the app once your takes are done.",
            e_stop::local_now()
        ));
    }
}

#[cfg(test)]
std::thread_local! {
    /// For a test: how many of the next blocks of sound crash the reading.
    pub(super) static CRASHES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// For a test: where the reading of a block crashes.
#[cfg(test)]
pub(super) fn crash_if_asked() {
    let n = CRASHES.get();
    if n > 0 {
        CRASHES.set(n - 1);
        panic!("a test's crash");
    }
}
