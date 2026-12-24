//! How a guided test names a position and a length in its words: its
//! table, Copy, CSV and notes, its Start button's hover and its footer
//! (Hugh on #2128). Lengths are core `figure_text::duration_text`, as the
//! Settle and Each Position fields write them (#1960).

use super::{Kind, Test};
use crate::app::position::Names;
use timegrapher_core::figure_text::duration_text;
use timegrapher_core::session;
use timegrapher_core::stand::note::{self, StandNote};

/// A position as the app names it: "Crown Up (CU, 3H)", the hobby
/// code with the Swiss laboratory name beside it, or "Dial Up (DU)".
pub fn position_label(p: session::Position) -> String {
    p.display_label()
}

impl Kind {
    /// A position in the test's table, Copy, CSV and notes: Dynamic Poise's
    /// by the hour, "Crown Down (9H)", whose buttons, chips and picture all
    /// say the hour, else "Crown Up (CU, 3H)" ([`position_label`]).
    pub fn row_label(self, p: session::Position) -> String {
        match self {
            Kind::Poise => p.label(),
            Kind::Positions | Kind::Complication => position_label(p),
        }
    }

    /// A motorised stand's `notes` in core's words, each once, naming the
    /// positions as the test's rows do.
    pub fn stand_words(self, notes: &[StandNote]) -> Vec<String> {
        note::words(notes, |p| self.row_label(p))
    }

    /// A position's row label as shown in `names` (#1994): in Crown,
    /// [`Kind::row_label`]; another choice's own, "9 Down". Core's
    /// labels, as its text report gives them.
    pub fn shown_label(self, p: session::Position, names: Names) -> String {
        match self {
            Kind::Poise => p.poise_label_in(names),
            Kind::Positions | Kind::Complication => p.label_in(names),
        }
    }

    /// The row labelled `label` ([`Kind::row_label`], which matches rows)
    /// as shown in `names`; a label of no position as it is.
    pub fn shown_row(self, label: &str, names: Names) -> String {
        crate::app::Position::TEN
            .iter()
            .find(|p| self.row_label(p.core()) == label)
            .map_or_else(|| label.to_string(), |p| self.shown_label(p.core(), names))
    }

    /// The other names of the row labelled `label`, "Also: …", for its
    /// hover; empty for a label of no position or one with none.
    pub fn shown_also(self, label: &str, names: Names) -> &'static str {
        crate::app::Position::TEN
            .iter()
            .find(|p| self.row_label(p.core()) == label)
            .map_or("", |p| p.also_in(names))
    }
}

impl Test {
    /// The Start button on turning to the next position, and its hover
    /// ([`Self::start_hint`]): "Start 7H30 Measurement". Empty after the
    /// last.
    pub(super) fn start_button(&self) -> (String, String) {
        let n = self.step + 1;
        match self.next_position() {
            Some(_) => (
                format!("Start {} Measurement", self.step_code(n)),
                self.start_hint(n),
            ),
            None => (String::new(), String::new()),
        }
    }

    /// The hover on Start Measurement for step `n`: "Press once the watch
    /// is crown up: it settles for 20 s, then Crown Up is measured for 1
    /// min".
    pub(super) fn start_hint(&self, n: usize) -> String {
        format!(
            "Press once the watch is {}: it settles for {}, then {} is measured for {}",
            self.step_state(n),
            duration_text(self.settle_s),
            self.step_name(n),
            duration_text(self.measure_s)
        )
    }

    /// The line under a test's table: how long each position settles and
    /// is measured, and how to read the results.
    pub(super) fn footer_text(&self) -> String {
        format!(
            "Each position settles {} and is measured for {}. Beat error is a size: \
             which beat is longer depends on the beat the analysis locked on first.",
            duration_text(self.settle_s),
            duration_text(self.measure_s)
        )
    }
}
