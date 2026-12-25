//! What a reading says while its verdict waits, under [`SHORT_SPAN_S`] of
//! sound (#2333), split from `measure` by concern.

use super::SHORT_SPAN_S;

/// Why a reading still waiting for its verdict counts no beats of a
/// watch yet: "beats not counted under 10 s of sound" (Hugh 137 on
/// #3008). It says counting waits, not that beats were missed; "of
/// sound" is [`super::not_assessed_text`]'s word, so the two read as one
/// rule.
pub fn beats_not_counted_text() -> String {
    format!("beats not counted under {SHORT_SPAN_S:.0} s of sound")
}

/// Why a reading still waiting gives no readings, where the sound's length
/// is not said beside it: no watch is heard yet, so no beats span anything
/// (#3837).
pub fn waiting_text() -> String {
    format!(
        "The sound is under the {SHORT_SPAN_S:.0} s needed to judge whether it has a regular beat."
    )
}

/// `s` seconds to `digits` decimals beside the [`SHORT_SPAN_S`] limit: a
/// length under it never reads as the limit itself, so 9.97 s is "9.9"
/// (#3837).
pub(super) fn seconds_text(s: f64, digits: usize) -> String {
    let unit = 10f64.powi(digits as i32);
    if s < SHORT_SPAN_S && (s * unit).round() >= SHORT_SPAN_S * unit {
        return crate::library::fixed_text((s * 10.0).floor() / 10.0, 1);
    }
    crate::library::fixed_text(s, digits)
}

#[cfg(test)]
mod tests {
    /// A length under the limit never rounds up to it (#3837).
    #[test]
    fn a_length_under_the_limit_never_reads_as_the_limit() {
        use crate::measure::{not_assessed_text, Caveat};
        assert_eq!(
            not_assessed_text(9.97),
            "Beat regularity not assessed: 9.9 s of sound, 10 s needed"
        );
        let c = Caveat::ShortSpan { span_s: 9.7 };
        assert_eq!(c.short(52.0, 0).unwrap(), "9.7 s of beats");
        assert!(c.long(None).unwrap().starts_with("The beats span 9.7 s, "));
        assert_eq!(super::seconds_text(9.4, 0), "9");
        assert_eq!(super::seconds_text(10.0, 1), "10.0");
    }

    #[test]
    fn the_words_name_the_wait() {
        assert_eq!(
            super::beats_not_counted_text(),
            "beats not counted under 10 s of sound"
        );
    }
}
