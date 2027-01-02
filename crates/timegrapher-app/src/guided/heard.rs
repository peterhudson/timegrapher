//! A guided test read as it is heard: each position once its beats are
//! final, and read again with each one after it (#4518) and once live's
//! template built again times them anew, so its table reads as the test's
//! end reads it (#2510).

use super::Test;
use timegrapher_core::clock::ClockFit;
use timegrapher_core::stream::BeatLog;

impl Test {
    /// Read the positions measured so far once another has been, so the
    /// pane's table fills in as the test goes: each one whose beats are
    /// final to its end, `settled_s` (core's `LiveAnalyzer::settled_s`), so
    /// it reads as it does once the test ends (#2510). Those before the new
    /// one are read again beside it: one too short for its own ± borrows
    /// its noise from every stop heard, as at the end (#4518). Every
    /// position is read on one clock: where `clock` is not the one those so
    /// far were read on, they are read again on it (Norm 263's ruling on
    /// #3480).
    pub fn read_new(
        &mut self,
        log: &BeatLog,
        clock: Option<&ClockFit>,
        masked: &[(f64, f64)],
        settled_s: f64,
    ) {
        let ppm = clock.map(|c| c.ppm);
        if self.read_on_another_clock(ppm) {
            self.done.clear();
        }
        self.read_ppm = ppm;
        self.read_corrected = clock.is_some_and(ClockFit::corrects);
        let settled = self.spans.iter().take_while(|s| s.2 <= settled_s).count();
        if settled > self.done.len() || self.read_beside_given_up() {
            self.done = self.read_first(settled, log, clock, masked);
            self.read_beside = self.spans.len();
        }
    }

    /// Whether the positions read so far were read beside a measurement
    /// given up since (Measure Again), which one may have borrowed its
    /// noise from, and are to be read again ([`Self::read_new`], #4518).
    pub fn read_beside_given_up(&self) -> bool {
        self.readings.is_none() && !self.done.is_empty() && self.spans.len() < self.read_beside
    }

    /// Whether the positions read so far were read before live's template
    /// built again took over at `switch`, and are to be read again
    /// ([`Self::read_on`]).
    pub fn read_after(&self, switch: Option<f64>) -> bool {
        self.readings.is_none() && switch != self.read_after_switch
    }

    /// Whether the positions read so far were read on another clock than
    /// one `ppm` fast (none for the card's own), and are to be read again
    /// ([`Self::read_new`]).
    pub fn read_on_another_clock(&self, ppm: Option<f64>) -> bool {
        self.readings.is_none() && !self.done.is_empty() && ppm != self.read_ppm
    }

    /// [`Self::read_new`] as the test goes, on live's beats with its
    /// template built again at `switch` (core's
    /// `LiveAnalyzer::template_switch_s`): once it has taken over since
    /// the positions so far were read, they are read again on the beats it
    /// timed, as the test's end reads them (#2510).
    pub fn read_on(
        &mut self,
        log: &BeatLog,
        clock: Option<&ClockFit>,
        masked: &[(f64, f64)],
        settled_s: f64,
        switch: Option<f64>,
    ) {
        if self.readings.is_some() {
            return;
        }
        if switch != self.read_after_switch {
            self.read_after_switch = switch;
            self.done.clear();
        }
        self.read_new(log, clock, masked, settled_s);
    }
}
