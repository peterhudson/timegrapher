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

#[cfg(test)]
mod tests {
    #[test]
    fn the_words_name_the_wait() {
        assert_eq!(
            super::beats_not_counted_text(),
            "beats not counted under 10 s of sound"
        );
    }
}
