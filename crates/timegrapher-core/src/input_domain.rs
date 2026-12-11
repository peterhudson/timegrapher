//! Shared scalar domains used by explicit CLI/MCP input parsers and selected
//! Manifest consumption points, before their analysis or recording work.
//! These are mathematical/type constraints, not empirical watch operating
//! ranges, except the lift angle's [`LIFT_RANGE_DEG`] and the beat rate's
//! [`BPH_RANGE`], one rule each for every surface.
//! Other persisted/programmatic configurations are not automatically validated.

/// The beat rates that can be set, bph: whole numbers from the slowest
/// standard rate to the fastest ([`crate::beats::STANDARD_BPH`]), the
/// range the engine is tested over (Norm on #2224). One rule for
/// `--bph`, MCP, session files and the library.
pub const BPH_RANGE: std::ops::RangeInclusive<u32> = 12_000..=72_000;

/// Why a beat rate outside [`BPH_RANGE`] is refused.
pub const BPH_RANGE_TEXT: &str = "beat rate must be a whole number from 12000 to 72000 bph";

/// Why a beat rate typed in the app is refused, short enough for its
/// status bar to show whole (Hugh 124 on #2950): [`BPH_RANGE`]'s rule,
/// from its ends. [`BPH_RANGE_TEXT`] stays the command line's.
pub fn bph_refused_text() -> String {
    format!(
        "Beat rate: a whole number, {} to {} bph",
        BPH_RANGE.start(),
        BPH_RANGE.end()
    )
}

/// Why a beat rate `whose` gives (`the IWC 9520's`, `Grandpa's`) is
/// not read at: it lies outside [`BPH_RANGE`], so it is set aside.
pub fn bph_set_aside_text(whose: &str, bph: u32) -> String {
    format!(
        "{whose} beat rate of {bph} bph is set aside, outside {} to {} bph",
        BPH_RANGE.start(),
        BPH_RANGE.end()
    )
}

/// A beat rate typed as text: [`bph`] of a whole number, else refused with
/// the same words (the CLI's `--bph`, the app's `--headless --bph`).
pub fn bph_text(text: &str) -> Result<u32, String> {
    bph(text
        .parse::<u64>()
        .map_err(|_| BPH_RANGE_TEXT.to_string())?)
}

/// `value` if it lies in [`BPH_RANGE`].
pub fn bph(value: u64) -> Result<u32, String> {
    u32::try_from(value)
        .ok()
        .filter(|v| BPH_RANGE.contains(v))
        .ok_or_else(|| BPH_RANGE_TEXT.into())
}

pub fn escape_teeth(value: u32) -> Result<u32, String> {
    if value == 0 {
        Err("escape teeth must be a positive integer".into())
    } else {
        Ok(value)
    }
}

/// The lift angles accepted, degrees: what the app lets a person type in,
/// and what [`lift_deg`] lets through from the command line, MCP and
/// session files.
pub const LIFT_RANGE_DEG: std::ops::RangeInclusive<f64> = 10.0..=90.0;

/// `value` if it lies in [`LIFT_RANGE_DEG`].
pub fn lift_deg(value: f64) -> Result<f64, String> {
    if !LIFT_RANGE_DEG.contains(&value) {
        Err(LIFT_RANGE_TEXT.into())
    } else {
        Ok(value)
    }
}

/// A clock scale must advance time: correction divides by
/// [`crate::clock::card_scale`], 1 - ppm * 1e-6.
pub fn card_ppm(value: f64) -> Result<f64, String> {
    let factor = crate::clock::card_scale(value);
    if !value.is_finite() || !factor.is_finite() || factor <= 0.0 {
        Err("card ppm must be finite and under 1000000 (the card's clock must run)".into())
    } else {
        Ok(value)
    }
}

/// Why a lift angle outside [`LIFT_RANGE_DEG`] is refused.
pub const LIFT_RANGE_TEXT: &str = "lift angle must be from 10 to 90 degrees";

/// `value` if it is one of the averaging times the app offers
/// ([`crate::live::AVERAGES`]).
pub fn average_s(value: f64) -> Result<f64, String> {
    if crate::live::AVERAGES.contains(&value) {
        Ok(value)
    } else {
        let offered: Vec<String> = crate::live::AVERAGES
            .iter()
            .map(|a| a.to_string())
            .collect();
        Err(format!(
            "the averaging time must be one of {} seconds",
            offered.join(", ")
        ))
    }
}

/// `value` if it is a finite number above `min`: a filter's frequency,
/// a length of time, a synthetic watch's amplitude (#1650). NaN and the
/// infinities pass no comparison a flag can be checked by, so they are
/// refused here, before any analysis reads them.
pub fn above(value: f64, min: f64) -> Result<f64, String> {
    if value.is_finite() && value > min {
        Ok(value)
    } else {
        Err(format!("must be a finite number above {min}"))
    }
}

/// `value` if it is a finite number of at least `min`: a start time, a
/// time since winding, a margin (#1650).
pub fn at_least(value: f64, min: f64) -> Result<f64, String> {
    if value.is_finite() && value >= min {
        Ok(value)
    } else {
        Err(format!("must be a finite number of at least {min}"))
    }
}

/// `value` if it is finite: a signed figure such as a synthetic watch's
/// rate (#1650).
pub fn finite(value: f64) -> Result<f64, String> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err("must be a finite number".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_from_flags_are_finite() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(above(bad, 0.0).is_err());
            assert!(at_least(bad, 0.0).is_err());
            assert!(finite(bad).is_err());
        }
        assert!(above(0.0, 0.0).is_err());
        assert_eq!(above(1500.0, 0.0), Ok(1500.0));
        assert_eq!(at_least(0.0, 0.0), Ok(0.0));
        assert!(at_least(-1.0, 0.0).is_err());
        assert_eq!(finite(-30.0), Ok(-30.0));
    }

    #[test]
    fn explicit_scalar_domains_have_no_empirical_operating_limits_but_lift() {
        assert!(bph(0).is_err());
        assert!(bph(u32::MAX as u64 + 1).is_err());
        assert_eq!(bph(12_000).unwrap(), 12_000);
        assert_eq!(bph(72_000).unwrap(), 72_000);
        assert!(escape_teeth(0).is_err());
        assert_eq!(escape_teeth(u32::MAX).unwrap(), u32::MAX);
        for value in [
            0.0,
            -0.0,
            -1.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
            9.99,
            90.01,
            f64::MAX,
        ] {
            assert_eq!(lift_deg(value), Err(LIFT_RANGE_TEXT.to_string()), "{value}");
        }
        for value in [10.0, 52.0, 90.0] {
            assert_eq!(lift_deg(value).unwrap().to_bits(), value.to_bits());
        }
        assert!(LIFT_RANGE_DEG.contains(&crate::take::DEFAULT_LIFT_DEG));
        assert_eq!(
            LIFT_RANGE_TEXT,
            format!(
                "lift angle must be from {} to {} degrees",
                LIFT_RANGE_DEG.start(),
                LIFT_RANGE_DEG.end()
            )
        );
        for value in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1_000_000.0,
            1_000_001.0,
        ] {
            assert!(card_ppm(value).is_err());
        }
        for value in [999_999.999_999_999_9, 12.5, 0.0, -0.0, -12.5, -f64::MAX] {
            assert_eq!(card_ppm(value).unwrap().to_bits(), value.to_bits());
        }
    }

    #[test]
    fn only_the_averaging_times_the_app_offers_are_taken() {
        for a in crate::live::AVERAGES {
            assert_eq!(average_s(a), Ok(a));
        }
        for a in [0.0, 5.0, 61.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                average_s(a),
                Err("the averaging time must be one of 2, 4, 8, 10, 12, 20, 30, 60 seconds".into()),
                "{a}"
            );
        }
    }

    /// Any whole rate from 12,000 to 72,000 bph is taken, the ends
    /// included; one outside says the range (Norm on #2224).
    #[test]
    fn a_beat_rate_is_taken_from_12000_to_72000_bph() {
        for b in [12_000, 17_570, 18_000, 28_800, 72_000] {
            assert_eq!(bph(b), Ok(b as u32), "{b}");
        }
        for b in [0, 1, 8_000, 11_999, 72_001, u32::MAX as u64, u64::MAX] {
            assert_eq!(bph(b), Err(BPH_RANGE_TEXT.to_string()), "{b}");
        }
        assert_eq!(
            BPH_RANGE_TEXT,
            format!(
                "beat rate must be a whole number from {} to {} bph",
                BPH_RANGE.start(),
                BPH_RANGE.end()
            )
        );
    }

    /// A rate typed as text is taken whole or refused with the range.
    #[test]
    fn a_beat_rate_typed_as_text_is_whole_or_refused() {
        assert_eq!(bph_text("17570"), Ok(17_570));
        for t in ["17570.5", "17570.0", "abc", "", "-18000", "11999", "72001"] {
            assert_eq!(bph_text(t), Err(BPH_RANGE_TEXT.to_string()), "{t}");
        }
    }

    /// The app's refusal names the range's ends, short enough for the
    /// status bar to show whole (Hugh 124 on #2950).
    #[test]
    fn a_typed_rate_refused_is_said_in_48_characters() {
        let t = bph_refused_text();
        assert_eq!(t, "Beat rate: a whole number, 12000 to 72000 bph");
        assert!(t.chars().count() <= 48, "{t}");
    }

    /// The range runs from the slowest standard rate to the fastest.
    #[test]
    fn the_beat_rate_range_ends_at_the_standard_rates() {
        let standard = crate::beats::STANDARD_BPH;
        assert_eq!(*BPH_RANGE.start(), standard[0]);
        assert_eq!(*BPH_RANGE.end(), standard[standard.len() - 1]);
        assert!(standard.iter().all(|b| BPH_RANGE.contains(b)));
    }
}
