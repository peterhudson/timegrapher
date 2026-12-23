//! Set Up during a take (#3348, Hugh 211's spec, Norm 258's ruling).
//!
//! Set Up… on a station that listens holds that one stand as the E-STOP
//! holds each ([`super::e_stop`]), by the same hold, mask and resume: the
//! take keeps recording, nothing heard from the click to the end of the
//! settle after the resume counts for any position, and a test, run or
//! plan step measuring on it pauses. Other stations are untouched. There
//! is no E-STOP chip or All Clear sheet for this hold: Set Up's own sheet
//! is on screen.
//!
//! A stand's port opens for one at a time, so each thread that holds it
//! open for a test, run, plan or card lends it first, closing the port,
//! and Set Up opens once all have. Closing Set Up resumes the stand as All
//! Clear's Resume does for one row: each thread opens it afresh through
//! core's one opener, and turns it back to where the take is held (asking
//! first whether it matches its drawing where core lost track); then the
//! watch settles and the test goes on. With no test's stand open, one is
//! opened for the Current Position card and lent the same way, so it turns
//! back first too (#3625). Where Set Up changed the
//! stand's set-up, as core's Set Up says ([`SetUp::changed`]: it kept
//! Which Motor's answers, Match's zeros, a taught position or limits),
//! the measurement held part way measures its whole time again (Norm 258,
//! section 2, on #3351). Esc in Set Up is the E-STOP for every
//! stand, as anywhere: All Clear then resumes this one once Set Up has
//! closed.
//!
//! [`SetUp::changed`]: timegrapher_core::stand::setup::SetUp::changed

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Set Up holding its station's stand while the take goes on.
pub(crate) struct SetUpHold {
    pub(super) station: usize,
    /// Set Up waits for the stand's port to be lent: `Some(at_match)`
    /// until it opens, at Match when the person said the stand doesn't
    /// match its drawing.
    opening: Option<bool>,
    /// Set Up's word on whether it changed the stand
    /// ([`super::stand_setup::StandSetup::changed`]), once it opened.
    changed: Option<Arc<AtomicBool>>,
    /// Set Up has closed: the stand turns back. Whether a turn of its
    /// was held part way, which it finishes instead.
    back: Option<bool>,
}

impl SetUpHold {
    /// Whether Set Up has closed and the stand turns back.
    pub(super) fn turns_back(&self) -> bool {
        self.back.is_some()
    }

    /// Whether it is station `i`'s stand, turning back.
    pub(super) fn turns_back_on(&self, i: usize) -> bool {
        self.station == i && self.turns_back()
    }
}

impl TimegrapherApp {
    /// Whether Set Up holds station `i`'s stand while its take goes on.
    pub(super) fn set_up_holds(&self, i: usize) -> bool {
        (self.stands.hold.iter().chain(&self.stands.backs)).any(|h| h.station == i)
    }

    /// Whether station `i`'s stand turns back after Set Up closed.
    pub(super) fn set_up_turns_back(&self, i: usize) -> bool {
        (self.stands.hold.iter().chain(&self.stands.backs)).any(|h| h.turns_back_on(i))
    }

    /// The E-STOP while Set Up waits for a stand to be lent: it doesn't
    /// open, so it moves nothing after (#3416). All Clear takes a stand
    /// already lent back.
    pub(super) fn e_stop_set_up_opening(&mut self) {
        if (self.stands.hold.as_ref()).is_some_and(|h| h.opening.is_some()) {
            self.stands.hold = None;
        }
    }

    /// Whether Set Up on station `i` holds its stand: its station listens,
    /// or the E-STOP holds the stand, which a test may hold open.
    pub(super) fn set_up_must_hold(&self, i: usize) -> bool {
        self.station_listening(i) || self.e_stop_holds(i)
    }

    /// Why Set Up can't open while one holds a stand: it waits for that
    /// stand to be lent, or to turn back.
    pub(super) fn set_up_hold_refused(&self) -> Option<String> {
        let h = (self.stands.hold.as_ref()).or(self.stands.backs.first())?;
        Some(match h.back {
            Some(_) => format!("Wait for {} to turn back", self.stand_called(h.station)),
            None => "Wait for Set Up to close".into(),
        })
    }

    /// The bench listening for station `i`, by its place in tab order.
    pub(super) fn bench_index_of(&mut self, i: usize) -> Option<usize> {
        (0..self.bench_count())
            .find(|&b| self.with_bench(b, |a| a.bench.listens_for(i)) == Some(true))
    }

    /// Set Up on station `i` while its take goes on, at Match if
    /// `at_match`: its stand is held as the E-STOP holds it (unless the
    /// E-STOP holds it already: one held stretch, Norm 258), each thread
    /// with it open lends it, and Set Up opens once all have.
    pub(super) fn hold_for_set_up(&mut self, ctx: &egui::Context, i: usize, at_match: bool) {
        let stopped = self.e_stop_holds(i);
        // Another stand still turning back goes on.
        self.stands.backs.extend(self.stands.hold.take());
        self.stands.backs.retain(|h| h.station != i);
        self.stands.hold = Some(SetUpHold {
            station: i,
            opening: Some(at_match),
            changed: None,
            back: None,
        });
        applog::info(&format!(
            "Set Up holds {} while its take goes on",
            self.stand_called(i)
        ));
        if let Some(b) = self.bench_index_of(i) {
            self.with_bench(b, |a| {
                if !stopped {
                    a.hold_bench();
                    a.held_span();
                }
                for s in a.bench_stands() {
                    s.lend();
                }
                if let Some(rs) = a.bench.test.reserve_stand.as_mut() {
                    rs.starts_afresh();
                }
            });
        }
        self.set_up_hold_follow(ctx);
    }

    /// Each frame while Set Up holds a stand: Set Up opens once the stand
    /// is lent; once Set Up has closed, the stand turns back, and then
    /// resumes as All Clear resumes it.
    pub(super) fn set_up_hold_follow(&mut self, ctx: &egui::Context) {
        for h in std::mem::take(&mut self.stands.backs) {
            if let Some(h) = self.turned_back(ctx, h) {
                self.stands.backs.push(h);
            }
        }
        let Some(h) = self.stands.hold.as_ref() else {
            return;
        };
        let (i, opening, back) = (h.station, h.opening, h.back);
        let bench = self.bench_index_of(i);
        let on_bench = |a: &mut Self, f: &mut dyn FnMut(&mut Self) -> bool| {
            bench
                .and_then(|b| a.with_bench(b, |a| f(a)))
                .unwrap_or(false)
        };
        let repaint = Duration::from_millis(50);
        if let Some(at_match) = opening {
            if on_bench(self, &mut |a| a.bench_stands().iter().any(|s| !s.lent())) {
                return ctx.request_repaint_after(repaint);
            }
            self.open_set_up(ctx, i, at_match);
            let changed = (self.stands.setup.as_ref()).map(|s| Arc::clone(&s.changed));
            if let Some(h) = self.stands.hold.as_mut() {
                (h.opening, h.changed) = (None, changed);
            }
            return;
        }
        if back.is_none() {
            if self.stands.setup.is_some() {
                return;
            }
            // Set Up has closed. Its thread lets go of the flag as it
            // ends, its last keep made and the port closed.
            let flag = self.stands.hold.as_ref().and_then(|h| h.changed.as_ref());
            if flag.is_some_and(|f| Arc::strong_count(f) > 1) {
                return ctx.request_repaint_after(repaint);
            }
            let changed = flag.is_some_and(|f| f.load(Ordering::Relaxed));
            on_bench(self, &mut |a| {
                a.bench.test.set_up_changed |= changed;
                a.card_turns_back();
                true
            });
            // The E-STOP holds it still: All Clear resumes it.
            if self.e_stop_holds(i) {
                self.stands.hold = None;
                return;
            }
            let turning = on_bench(self, &mut |a| {
                let t = a.bench_turning();
                a.release_bench();
                t
            });
            if let Some(h) = self.stands.hold.as_mut() {
                h.back = Some(turning);
            }
        }
        if let Some(h) = self.stands.hold.take() {
            self.stands.hold = self.turned_back(ctx, h);
        }
    }

    /// `h`, taken from the stands held, its stand turning back: given
    /// back while it still turns, and else its measurement resumes. Esc
    /// while it turned back: the turn waits for All Clear, which lets it
    /// finish ([`Self::all_clear_after_set_up`]).
    fn turned_back(&mut self, ctx: &egui::Context, h: SetUpHold) -> Option<SetUpHold> {
        if self.e_stop_holds(h.station) {
            return Some(h);
        }
        let bench = self.bench_index_of(h.station);
        // The card's is back once its answer is taken in, so one that
        // failed has stopped what listens before anything resumes.
        let returning = |a: &mut Self| {
            a.follow_card_turn();
            let card = (a.bench.test.card_turn.as_ref()).is_some_and(|t| t.turns_back());
            card || a.bench_stands().iter().any(|s| s.returning())
        };
        if bench.and_then(|b| self.with_bench(b, returning)) == Some(true) {
            ctx.request_repaint_after(Duration::from_millis(50));
            return Some(h);
        }
        if let Some(b) = bench {
            self.with_bench(b, |a| a.resume_bench(h.back == Some(true)));
        }
        None
    }

    /// All Clear for station `i`, whose stand was lent to Set Up while
    /// the E-STOP held it: it turns back before it resumes, as after Set
    /// Up. So does one the E-STOP stopped as it turned back. False when it
    /// wasn't lent, or Set Up holds it still.
    pub(super) fn all_clear_after_set_up(&mut self, i: usize) -> bool {
        let stopped = self.set_up_turns_back(i);
        if self.set_up_holds(i) && !stopped {
            return false;
        }
        let Some(b) = self.bench_index_of(i) else {
            return false;
        };
        if stopped {
            self.with_bench(b, |a| a.release_bench());
            return true;
        }
        let lent = self.with_bench(b, |a| a.bench_stands().iter().any(|s| s.lent()));
        if lent != Some(true) {
            return false;
        }
        let turning = self.with_bench(b, |a| {
            let t = a.bench_turning();
            a.release_bench();
            t
        });
        let back = SetUpHold {
            station: i,
            opening: None,
            changed: None,
            back: turning,
        };
        match self.stands.hold {
            None => self.stands.hold = Some(back),
            Some(_) => self.stands.backs.push(back),
        }
        true
    }
}

#[cfg(test)]
#[path = "set_up_hold_tests.rs"]
pub(crate) mod tests;
