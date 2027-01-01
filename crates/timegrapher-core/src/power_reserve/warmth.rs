//! The temperature in a run's hours (#739): the mean of what the take's log
//! has in each ([`crate::temperature::log::Log::mean`]), its chart and its
//! column, the same on every surface. It changes no other figure.

use super::{Hour, Sound};
use crate::chart_scale;
use crate::clean::Cuts;
use crate::figure_text::{fixed_text, true_minus};

/// Its chart's name and unit, and what a switch of it says.
pub const CHART: (&str, &str, &str) = (
    "Temperature",
    "°C",
    "The mean temperature logged in each hour",
);

/// Its column in the hours table: its name, unit and what it holds.
pub const COLUMN: (&str, &str, &str) = (
    "Temp.",
    "°C",
    "The mean temperature logged over the row, where at least 90% of it was logged",
);

/// Why a row of that column is a dash.
pub const TOO_LITTLE: &str = "Too little of this row's temperature was logged";

/// Why there is no chart or column of it.
pub const NONE: &str = "No hour here has enough temperature logged";

/// `hours` of the run at `run`, each given the mean of what was logged in
/// it ([`crate::temperature::log::Log::mean`]), or in the round its row is.
pub(super) fn with_temperature(
    mut hours: Vec<Hour>,
    sound: &Sound,
    cuts: &Cuts,
    (first_s, last_s): (f64, f64),
) -> Vec<Hour> {
    if sound.temperature.is_empty() {
        return hours;
    }
    let t0 = cuts.true_time(first_s);
    for h in &mut hours {
        let from = t0 + 3600.0 * h.start_h();
        let span = [from, from + h.span_s].map(|t| cuts.audio_time(t, first_s, last_s));
        h.temperature_c = sound.temperature.mean(span.into(), h.span_s);
    }
    hours
}

impl Hour {
    /// Its temperature as the table writes it under the column's unit:
    /// "22.5".
    pub fn temperature_text(&self) -> Option<String> {
        self.temperature_c.map(|c| true_minus(&fixed_text(c, 1)))
    }

    /// The same with its unit, as the chart's hover writes it: "22.5 °C".
    pub fn temperature_hover(&self) -> Option<String> {
        Some(format!("{} {}", self.temperature_text()?, CHART.1))
    }
}

/// Whether the run has a chart and a column of it: some hour has one.
pub fn logged(hours: &[Hour]) -> bool {
    hours.iter().any(|h| h.temperature_c.is_some())
}

/// Its chart's value axis, [lo, hi, step]: round ends about the hours'
/// figures, at least [`crate::temperature::LEAST_SPAN_C`] apart. None for
/// no figures.
pub fn axis(hours: &[Hour]) -> Option<[f64; 3]> {
    let values: Vec<f64> = hours.iter().filter_map(|h| h.temperature_c).collect();
    let (lo, hi) = chart_scale::data_range(&values)?;
    let mid = 0.5 * (lo + hi);
    let half = (0.5 * (hi - lo)).max(0.5 * crate::temperature::LEAST_SPAN_C);
    let (lo, hi, step) = chart_scale::round_ends(mid - half, mid + half);
    Some([lo, hi, step])
}

#[cfg(test)]
#[path = "warmth_tests.rs"]
mod tests;
