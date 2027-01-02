//! A take's length, the one rule every surface shows (Norm on #2351).
//!
//! The length of a take is the length of its sound: the frames recorded
//! divided by the sample rate, on the sound card's clock. It is the figure
//! the recorder saves as `duration_s`, the one the Listen card shows while
//! listening, the Watches row and library list give, and the command line
//! prints as a take's length. It is not the span on true time (the clock
//! mapped, gaps in), which differs by the card's error and a gap holds no
//! sound; nor the Paper Strip's span after Fit, which ends at the watch's
//! last beat. Readings stay on true time; only the length shown is this.

use crate::library;
use std::path::PathBuf;

/// The length of `frames` of sound recorded at `sample_rate` Hz, seconds:
/// frames ÷ rate, on the sound card's clock. A rate of 0 gives 0.
pub fn length_s(frames: u64, sample_rate: u32) -> f64 {
    if sample_rate == 0 {
        return 0.0;
    }
    frames as f64 / f64::from(sample_rate)
}

/// The length of the sound in `files`, seconds: each file's frames ÷ its
/// rate, from its header ([`length_s`]). None when a header can't be read
/// or gives no length. A take's files whole give the take's length.
pub fn of_files(files: &[PathBuf]) -> Option<f64> {
    files
        .iter()
        .map(|f| {
            let i = crate::audio::info(f).ok()?;
            Some(length_s(i.frames?, i.sample_rate))
        })
        .sum()
}

/// A take's length as every surface writes it, but the list of takes in a
/// watch report, which has it to the minute in words: `length_s` seconds in
/// whole seconds, rounded, as `67:29:10`, or `4:05` under an hour
/// ([`library::length_text`]).
pub fn length_text(length_s: f64) -> String {
    library::length_text(length_s)
}

/// [`length_text`] of a take read only in the stretches `read` (all of it
/// where none are given) less those `masked` (each start and end, s), with
/// how long what is left out is together, each second once (#4013),
/// `5:00 (1:05 left out)`: its length alone where that is less than one
/// reading needs ([`crate::measure::SHORT_SPAN_S`]), as the bit before a
/// first beat is.
pub fn length_read_text(
    length_s: f64,
    read: Option<&[(f64, f64)]>,
    masked: &[(f64, f64)],
) -> String {
    let whole = [(0.0, length_s)];
    let read = crate::session::with_holes(read.unwrap_or(&whole), &[]);
    let masked = crate::session::with_holes(masked, &[]);
    let kept = |&(a, b): &(f64, f64)| b - a - crate::session::masked_within(&masked, a, b);
    let left_out_s = length_s - read.iter().map(kept).sum::<f64>();
    let length = length_text(length_s);
    if left_out_s < crate::measure::SHORT_SPAN_S {
        return length;
    }
    format!("{length} ({} left out)", length_text(left_out_s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaks::Break;
    use crate::clean::Cuts;
    use crate::clock::ClockFit;

    /// dd3255's own record: 11,661,618,860 frames at 48 kHz is 242,950.39 s,
    /// shown as 67:29:10 (#2351).
    #[test]
    fn a_takes_length_is_its_frames_over_its_rate() {
        let s = length_s(11_661_618_860, 48_000);
        assert!((s - 242_950.392_916_666_7).abs() < 1e-6, "{s}");
        assert_eq!(length_text(s), "67:29:10");
        assert_eq!(length_s(1, 0), 0.0);
        assert_eq!(length_text(length_s(44_100 * 245, 44_100)), "4:05");
    }

    /// A take on a card 50 ppm off, with a listed pause of 60 s: on true
    /// time it spans its sound, the card's error and the gap, but its length
    /// is its sound's alone (Norm on #2351, acceptance 2).
    #[test]
    fn a_takes_length_is_not_its_span_on_true_time() {
        let rate = 48_000;
        let sound_s = 2.0 * 3600.0;
        let frames = (sound_s * f64::from(rate)) as u64;
        let fit = ClockFit::fixed(50.0, sound_s);
        let pause = Break {
            audio_s: 3600.0,
            gap_s: 60.0,
        };
        let holes = Cuts::new(Some(&fit), std::slice::from_ref(&pause), &[]);
        let true_span = holes.true_time(sound_s);
        // The span on true time is the sound, off by the card's 50 ppm
        // (0.36 s over 2 h), plus the gap.
        let off = (true_span - sound_s - 60.0).abs();
        assert!((off - sound_s * 50e-6).abs() < 1e-3, "{true_span}");
        let length = length_s(frames, rate);
        assert_eq!(length, sound_s);
        assert_eq!(length_text(length), "2:00:00");
        assert_ne!(length_text(true_span), length_text(length));
    }

    /// What was left out counts only inside the take, and is not said where
    /// it is under 10 s.
    #[test]
    fn a_length_says_what_was_left_out_of_it() {
        let text = |masked: &[(f64, f64)]| length_read_text(300.0, None, masked);
        assert_eq!(text(&[]), "5:00");
        assert_eq!(text(&[(0.0, 9.9)]), "5:00");
        assert_eq!(text(&[(0.0, 60.0), (295.0, 400.0)]), "5:00 (1:05 left out)");
        // The time outside the stretches read, and the masks inside them:
        // one that reaches past a stretch, or over another, counts once.
        let read = [(20.0, 80.0), (120.0, 200.0)];
        let text = |masked: &[(f64, f64)]| length_read_text(300.0, Some(&read), masked);
        assert_eq!(text(&[]), "5:00 (2:40 left out)");
        assert_eq!(
            text(&[(0.0, 30.0), (150.0, 170.0), (160.0, 180.0)]),
            "5:00 (3:20 left out)"
        );
        assert_eq!(
            length_read_text(300.0, Some(&[]), &[]),
            "5:00 (5:00 left out)"
        );
    }
}
