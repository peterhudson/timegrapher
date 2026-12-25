//! Whether a long reading's rate rests on enough of its beats to give its
//! figures (Norm 119 on #2731), split from `measure` by concern.

use super::SHORT_SPAN_S;
use crate::beats::Beat;

/// The least span, s, of the beats a reading over [`SHORT_SPAN_S`] or more
/// must be fitted on to give its figures: 4 s, the next shorter Average
/// Over when the list ran 2, 4, 10 s, so a reading shown as 10 s or longer
/// never rests on less than a 4 s reading does (Norm 119 on #2731; 32
/// beats at 28,800, Norm 88 on #2696). Kept at 4 s when 8 s joined the
/// list (#3127, Norm 199 on #3134): 8 s is read as a short reading,
/// under [`SHORT_SPAN_S`]. A watch lost early in a long window, or just
/// back after a dropout, leaves a fit on a second or two of beats, which
/// reads several s/d off the watch's own rate. The same for every Average Over of 10 s
/// or more, and a time, not a count of beats.
pub const LEAST_FIT_SPAN_S: f64 = 4.0;

// The floor is shorter than the readings it holds back (Norm 199 on #3134).
const _: () = assert!(LEAST_FIT_SPAN_S < SHORT_SPAN_S);

/// The first and last of `beats` that the rate fit over them keeps
/// ([`crate::timing::fit_keeps`]), s: the beats a reading's rate rests
/// on, not the stretch they lie in. `None` where there is no fit.
pub fn fitted_ends(beats: &[Beat]) -> Option<(f64, f64)> {
    let keeps = crate::timing::fit_keeps(beats)?;
    let mut kept = beats
        .iter()
        .zip(keeps)
        .filter(|(_, k)| *k)
        .map(|(b, _)| b.time);
    let first = kept.next()?;
    Some((first, kept.next_back().unwrap_or(first)))
}

/// Whether a reading at `end_s` whose fit is too short to give figures
/// ([`enough`]) is a beat being found: its fitted beats run on to within
/// [`LEAST_FIT_SPAN_S`] of its end, a watch arriving whose figures come
/// once it has that much. Otherwise they are a watch lost early in the
/// window, and no regular beat is heard over it.
pub fn arriving(fitted_ends: Option<(f64, f64)>, end_s: f64) -> bool {
    fitted_ends.is_some_and(|(_, last)| end_s - last < LEAST_FIT_SPAN_S)
}

/// Whether a reading over `average_s`, its rate fitted on the beats from
/// and to `fitted_ends` ([`fitted_ends`]), may give its figures: always
/// under [`SHORT_SPAN_S`], and from it on [`LEAST_FIT_SPAN_S`] of fitted
/// beats or more. With no fit there are no figures to give, so nothing to
/// withhold here. Every reader of a reading over 10 s or more asks this.
pub fn enough(average_s: f64, fitted_ends: Option<(f64, f64)>) -> bool {
    enough_s(average_s, fitted_ends.map(|(a, b)| b - a))
}

/// [`enough`] of a reading fitted in pieces between its cuts, on
/// `fitted_s` seconds of beats in all
/// ([`crate::timing::fitted_span_s`]).
pub fn enough_s(average_s: f64, fitted_s: Option<f64>) -> bool {
    average_s < SHORT_SPAN_S || fitted_s.is_none_or(|s| s >= LEAST_FIT_SPAN_S)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The floor is the 4 s Average Over (Norm 119 on #2731), one the app
    /// offers; 8 s joining the list (#3127) leaves it at 4 s. That it is
    /// shorter than the readings it holds back is checked at compile time,
    /// beside the constant.
    #[test]
    fn the_least_fit_span_is_the_4_s_average() {
        assert_eq!(LEAST_FIT_SPAN_S, 4.0);
        assert!(crate::live::AVERAGES.contains(&LEAST_FIT_SPAN_S));
    }

    /// From 10 s on, a fit under 4 s of beats gives no figures; shorter
    /// averages, and readings with no fit, are not this rule's.
    #[test]
    fn a_long_reading_on_a_short_fit_gives_no_figures() {
        assert!(!enough(10.0, Some((28.05, 29.17))));
        assert!(!enough(60.0, Some((1.0, 4.99))));
        assert!(enough(10.0, Some((1.0, 1.0 + LEAST_FIT_SPAN_S))));
        assert!(enough(9.99, Some((1.0, 1.5))));
        assert!(enough(4.0, Some((1.0, 1.5))));
        assert!(enough(30.0, None));
    }

    /// A short fit whose beats run to the reading's end is a watch
    /// arriving; one that ends earlier is a watch lost early in it.
    #[test]
    fn a_short_fit_at_the_end_is_arriving() {
        assert!(arriving(Some((35.0, 37.9)), 38.0));
        assert!(!arriving(Some((28.05, 29.17)), 38.0));
        assert!(!arriving(None, 38.0));
    }

    /// The ends are those of the beats the fit keeps, not of the stretch
    /// (Norm 119's section 3; Trevor 218 on #2831): a lost beat before a
    /// run of 28,800 and a beat far off its line after it are not the
    /// span the rate rests on.
    #[test]
    fn the_fitted_ends_leave_out_beats_the_fit_drops() {
        let beat = |index: i64, quality: f32| Beat {
            index,
            time: 10.0 + index as f64 / 8.0 + ((index * 7) % 5 - 2) as f64 * 2e-5,
            quality,
        };
        let mut beats = vec![Beat {
            time: 8.0,
            ..beat(-16, 0.05)
        }];
        beats.extend((0..=24).map(|i| beat(i, 1.0)));
        beats.push(Beat {
            time: 13.2 + 0.03,
            ..beat(25, 1.0)
        });
        let (first, last) = fitted_ends(&beats).expect("a fit");
        assert!((first - beats[1].time).abs() < 1e-12, "first {first}");
        assert!((last - beats[25].time).abs() < 1e-12, "last {last}");
    }
}
