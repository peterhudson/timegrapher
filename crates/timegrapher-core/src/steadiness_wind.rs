//! A series' hours and the wind: since full wind only when it was given
//! (#1665).

use super::Config;

impl Config {
    /// Seconds from the take's first sound at `t` of the time read: with the
    /// time left out before it ([`Config::time_out`]) counted (#3823). The one
    /// place a series' hours are counted from.
    pub(crate) fn take_s(&self, t: f64) -> f64 {
        let k = self.time_out.partition_point(|o| o.0 <= t);
        t + k.checked_sub(1).map_or(0.0, |i| self.time_out[i].1)
    }

    /// The first of the time read at or after `take_s` seconds from the
    /// take's first sound: [`Self::take_s`] back.
    pub(super) fn read_from(&self, take_s: f64) -> f64 {
        let starts = |o: &(f64, f64)| o.0 + o.1 <= take_s;
        let k = self.time_out.partition_point(starts);
        let t = take_s - k.checked_sub(1).map_or(0.0, |i| self.time_out[i].1);
        self.time_out.get(k).map_or(t, |next| t.min(next.0))
    }
}

/// Hours since full wind `from_start_h` hours into a take begun
/// `wind_h` hours after full wind; `None` when the wind was not given,
/// which is never taken as full wind (#1665). The one place every
/// series figure's wind is read from.
pub fn hours_since_wind(wind_h: Option<f64>, from_start_h: f64) -> Option<f64> {
    wind_h.map(|w| w + from_start_h)
}

/// Hours `from`–`to` as a series' text gives them: "2.0–3.0 h after full
/// wind" when the wind was given, else "2.0–3.0 h into the take (wind not
/// given)", hours from the take's start that stand in for no state of
/// wind (#1665).
pub fn hours_words(from_h: f64, to_h: f64, wind_h: Option<f64>) -> String {
    let (a, b, of) = hours_parts(from_h, to_h, wind_h);
    format!("{a}–{b} h {of}")
}

/// [`hours_words`] as "From 2.0 h to 3.0 h after full wind", for a
/// sentence's start.
pub fn from_to_words(from_h: f64, to_h: f64, wind_h: Option<f64>) -> String {
    let (a, b, of) = hours_parts(from_h, to_h, wind_h);
    format!("From {a} h to {b} h {of}")
}

/// The two hours, to a tenth, and what they are counted from: the one
/// place a series' hours are put in words.
fn hours_parts(from_h: f64, to_h: f64, wind_h: Option<f64>) -> (String, String, String) {
    use crate::figure_text::fixed_text;
    match (
        hours_since_wind(wind_h, from_h),
        hours_since_wind(wind_h, to_h),
    ) {
        (Some(a), Some(b)) => (
            fixed_text(a, 1),
            fixed_text(b, 1),
            "after full wind".to_string(),
        ),
        _ => (
            fixed_text(from_h, 1),
            fixed_text(to_h, 1),
            format!("into the take ({})", crate::reading_text::WIND_NOT_GIVEN),
        ),
    }
}
