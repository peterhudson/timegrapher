//! The words of the caveats about window sides left out of the amplitude
//! (#1738, #2641), and when a reading carries the one for drops not apart,
//! and the range a side's amplitude is read in (#2853), split from
//! `measure` by concern.

use super::{plural, Caveat};

/// The range a side's amplitude is read in at the lift angle `lift_deg`,
/// as the out-of-range words give it: "74° to 380°" at 52°
/// ([`crate::amplitude::min_amplitude_deg`], #2853); where the lift is
/// not known here, the rule: "100° × lift / 70 to 380°".
pub(super) fn amplitude_range_words(lift_deg: Option<f64>) -> String {
    use crate::amplitude::{
        min_amplitude_deg, MAX_AMPLITUDE_DEG, SEARCH_LIFT_DEG, SEARCH_REACH_DEG,
    };
    match lift_deg {
        Some(l) => format!("{:.0}° to {MAX_AMPLITUDE_DEG:.0}°", min_amplitude_deg(l)),
        None => format!(
            "{SEARCH_REACH_DEG:.0}° × lift / {SEARCH_LIFT_DEG:.0} to {MAX_AMPLITUDE_DEG:.0}°"
        ),
    }
}

/// [`Caveat::FaintSidesWithheld`] as a sentence, for `sides` sides in
/// `windows` windows (Hugh's words on #1800).
pub(crate) fn faint_sides_text(sides: usize, windows: usize) -> String {
    let share = crate::amplitude::FAINT_SOUND_MAX_SHARE;
    let they = if sides == 1 { "It is" } else { "They are" };
    let whose = if windows == 1 {
        "that window's"
    } else {
        "those windows'"
    };
    format!(
        "{sides} side{} in {windows} window{} had an unlock sound too faint to tell from \
         noise: under {share:.2} of that side's usual level nearby. {they} left out of \
         {whose} amplitude and beat error.",
        plural(sides),
        plural(windows),
    )
}

/// [`Caveat::DropNotApart`] as a sentence, for `sides` sides in `windows`
/// windows (#2641, Hugh 81's words).
pub(crate) fn not_apart_text(sides: usize, windows: usize) -> String {
    let they = if sides == 1 { "It is" } else { "They are" };
    let count = if sides == 1 {
        "its unlock still counts"
    } else {
        "their unlocks still count"
    };
    let whose = if windows == 1 {
        "that window's"
    } else {
        "those windows'"
    };
    format!(
        "{sides} side{} in {windows} window{} had a drop that could not be told apart from \
         the sound before it. {they} left out of {whose} amplitude, but {count} for the \
         beat error.",
        plural(sides),
        plural(windows),
    )
}

/// Whether most of one side's `amplitude_windows` had a drop not apart
/// from the sound before it, and if so [`Caveat::DropNotApart`] with every
/// such side and window (#2641, Norm's ruling).
pub(crate) fn drop_not_apart(
    amplitude_windows: &[&crate::amplitude::AmplitudeWindow],
) -> Option<Caveat> {
    let apart = amplitude_windows
        .iter()
        .map(|w| w.not_apart().map(|e| e.is_some()));
    let per_side = [0, 1].map(|k| apart.clone().filter(|a| a[k]).count());
    let n = amplitude_windows.len();
    let sides = per_side[0] + per_side[1];
    let windows = apart.filter(|a| a.contains(&true)).count();
    per_side
        .iter()
        .any(|&c| 2 * c > n)
        .then_some(Caveat::DropNotApart { sides, windows })
}

#[cfg(test)]
mod tests {
    use super::super::{assess, Context};
    use super::Caveat;
    use crate::amplitude::AmplitudeWindow;

    /// A window, `apart` its sides whose drop was not apart.
    fn window(i: u32, apart: [bool; 2]) -> AmplitudeWindow {
        let mut w = AmplitudeWindow {
            start_s: 2.0 * f64::from(i),
            end_s: 2.0 * f64::from(i) + 2.0,
            even_deg: (!apart[0]).then_some(250.0),
            odd_deg: (!apart[1]).then_some(250.0),
            beat_error_ms: None,
            beat_error_unlock_ms: Some(0.1),
            even_unlock_ms: None,
            odd_unlock_ms: None,
            even_drop_ms: None,
            odd_drop_ms: None,
            extra: None,
            sound_1: [f32::NAN; 2],
        };
        w.set_not_apart(apart.map(|a| a.then_some([-6.0, -0.5])));
        w
    }

    /// The caveat a reading of `wins` carries, the watch heard or not.
    fn carried(wins: &[AmplitudeWindow], watch_heard: bool) -> Option<Caveat> {
        let refs: Vec<&AmplitudeWindow> = wins.iter().collect();
        let c = Context {
            watch_heard,
            lift_known: true,
            clock_known: true,
            beats: 100,
            expected: 100.0,
            span_s: 60.0,
            listened_s: 60.0,
            ..Default::default()
        };
        assess(&[], &refs, &c)
            .caveats
            .into_iter()
            .find(|c| matches!(c, Caveat::DropNotApart { .. }))
    }

    /// The caveat is carried only where one side's drop was not apart in
    /// more than half the windows, and then counts every such side of
    /// both, and the windows they sit in; never where no watch was heard
    /// (#2641).
    #[test]
    fn a_drop_not_apart_is_carried_where_most_of_a_sides_windows_are() {
        // Tick not apart in 3 of 5 windows, Tock in 1 of them and 1 more.
        let most = [
            window(0, [true, false]),
            window(1, [true, true]),
            window(2, [true, false]),
            window(3, [false, true]),
            window(4, [false, false]),
        ];
        assert_eq!(
            carried(&most, true),
            Some(Caveat::DropNotApart {
                sides: 5,
                windows: 4
            })
        );
        assert_eq!(carried(&most, false), None);
        // Half of each side is not most.
        let half = [
            window(0, [true, false]),
            window(1, [false, true]),
            window(2, [true, true]),
            window(3, [false, false]),
        ];
        assert_eq!(carried(&half, true), None);
        assert_eq!(carried(&[window(0, [false, false])], true), None);
    }

    /// Hugh 81's words for a drop not apart, whole, for one side and for
    /// many (#2641).
    #[test]
    fn a_drop_not_apart_is_worded_with_its_count() {
        let one = Caveat::DropNotApart {
            sides: 1,
            windows: 1,
        };
        let many = Caveat::DropNotApart {
            sides: 197,
            windows: 197,
        };
        assert_eq!(
            one.short(52.0, 0).as_deref(),
            Some("1 side left out, drop not distinct")
        );
        assert_eq!(
            many.short(52.0, 0).as_deref(),
            Some("197 sides left out, drop not distinct")
        );
        assert_eq!(
            one.long(None).as_deref(),
            Some(
                "1 side in 1 window had a drop that could not be told apart from the sound \
                 before it. It is left out of that window's amplitude, but its unlock still \
                 counts for the beat error."
            )
        );
        assert_eq!(
            many.long(None).as_deref(),
            Some(
                "197 sides in 197 windows had a drop that could not be told apart from the \
                 sound before it. They are left out of those windows' amplitude, but their \
                 unlocks still count for the beat error."
            )
        );
    }
}
