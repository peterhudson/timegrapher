//! A figure as text, the one rule every surface writes it by: its sign,
//! its ± and its place (math guide section 11; #806, #815, #1470).
//! Core keeps full precision and JSON is never rounded; only text is, once,
//! here.

/// A beat rate heard ([`crate::timing::MeasuredRate`]) as text, to its
/// place ([`base_digits::BEAT_RATE_HEARD`]): "17571 bph".
pub fn beat_rate_heard_text(bph: f64) -> String {
    format!("{} bph", fixed_text(bph, base_digits::BEAT_RATE_HEARD))
}

/// The beat rate heard beside the rate set, `set`, as the line under the
/// Rate figure gives it where there is room (Hugh 124 on #2223): "Heard
/// 17570 bph · -430 bph", the heard rate at its place and its offset
/// from the set rate ([`crate::timing::MeasuredRate::offset_from`]),
/// signed by [`signed_text`], so `+430`, and `0` with no sign. A screen
/// sets the minus as a true minus ([`true_minus`]).
pub fn heard_line_text(m: &crate::timing::MeasuredRate, set: u32) -> String {
    format!(
        "{} · {} bph",
        heard_line_short(m),
        signed_text(m.offset_from(set), base_digits::BEAT_RATE_HEARD)
    )
}

/// [`heard_line_text`] where the card has room only for the heard rate:
/// "Heard 17570 bph" (Hugh 124 on #2223, at a 1000 pt window).
pub fn heard_line_short(m: &crate::timing::MeasuredRate) -> String {
    format!("Heard {}", beat_rate_heard_text(m.bph))
}

/// What the heard line's hover says, and the Rate card's hover where
/// the line has no room (Hugh 124 and Norm 149 on #2223): "Beat rate
/// heard: 17570 ± 1 bph, from the same beats as the rate. 430 bph below
/// the 18000 bph set (2.4%)." The ± by the one ± rule ([`pm_text`]), only
/// where the rate has one; "above" for a positive offset; at an offset
/// of 0 the second sentence is left out. The percent is
/// `(heard / set − 1) × 100` from the unrounded heard rate, to 0.1%, and
/// left out where it rounds to 0.0% (Norm 149, point 6).
pub fn heard_hover_text(m: &crate::timing::MeasuredRate, set: u32) -> String {
    let digits = base_digits::BEAT_RATE_HEARD;
    let heard = match m.se.and_then(|se| pm_text(se, digits)) {
        Some(pm) => format!("{} ± {pm} bph", fixed_text(m.bph, digits)),
        None => beat_rate_heard_text(m.bph),
    };
    let first = format!("Beat rate heard: {heard}, from the same beats as the rate.");
    let offset = m.offset_from(set);
    if offset == 0.0 {
        return first;
    }
    let side = if offset < 0.0 { "below" } else { "above" };
    let share = fixed_text(
        ((m.bph / f64::from(set) - 1.0) * 100.0).abs(),
        HEARD_SHARE_DIGITS,
    );
    let share = if is_zero_text(&share) {
        String::new()
    } else {
        format!(" ({share}%)")
    };
    format!(
        "{first} {} bph {side} the {set} bph set{share}.",
        fixed_text(offset.abs(), digits)
    )
}

/// Decimals of the beat rate heard as a share of the rate set, percent
/// ([`heard_hover_text`]; math guide section 11, Norm 149 on #2223).
pub const HEARD_SHARE_DIGITS: usize = 1;

/// A signed figure as the app shows it, to `digits` decimals: `+1.2`,
/// `-1.2`, and a figure that rounds to zero takes no sign (`0.0`, never
/// `-0.0` or `+0.0`). The app sets the minus as a true minus sign.
pub fn signed_text(x: f64, digits: usize) -> String {
    let s = format!("{:.digits$}", x.abs());
    if is_zero_text(&s) {
        s
    } else if x < 0.0 {
        format!("-{s}")
    } else {
        format!("+{s}")
    }
}

/// Whether a figure's text, as [`signed_text`] or [`fixed_text`] writes it,
/// rounded to zero: digits all `0`, with no sign (`0.0`, `0`).
pub fn is_zero_text(text: &str) -> bool {
    text.bytes().all(|b| b == b'0' || b == b'.')
}

/// A figure to `digits` decimals with its sign as it is, but one that
/// rounds to zero written without a minus (`0.0`, never `-0.0`): the one
/// rule for that (#815). [`signed_text`] also adds a plus.
pub fn fixed_text(x: f64, digits: usize) -> String {
    let text = format!("{x:.digits$}");
    match text.strip_prefix('-') {
        Some(rest) if is_zero_text(rest) => rest.to_string(),
        _ => text,
    }
}

/// A number with up to one decimal, a whole one without: `45`, `2.5`.
pub fn plain_text(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// A length of time as the guided tests' Measure field shows it: `45 s`,
/// `90 s`, `1 min`, `5 min`, `2 h`, else `1:15:30` (the one rule, for the
/// field and for words that name a length to set, Hugh on #1960).
pub fn duration_text(v: f64) -> String {
    let s = v.round().max(0.0) as u64;
    // A whole minute reads as one, "1 min" beside "5 min", never "60 s".
    if s < 60 || (s < 120 && !s.is_multiple_of(60)) {
        format!("{} s", plain_text(v))
    } else if s.is_multiple_of(3600) {
        format!("{} h", s / 3600)
    } else if s.is_multiple_of(60) && s < 7200 {
        format!("{} min", s / 60)
    } else {
        crate::library::length_text(v)
    }
}

/// Text as a screen shows it: every hyphen-minus set as a true minus
/// sign (U+2212), `−1.2 s/d` rather than `-1.2 s/d`. The one place that
/// does it; text meant for a file or a pipe (CSV, JSON, the command
/// line) keeps the ASCII minus.
pub fn true_minus(text: &str) -> String {
    text.replace('-', "\u{2212}")
}

/// A sentence as a screen shows it: a hyphen-minus that starts a figure
/// (a digit or a point and a digit follow it, and no letter or digit
/// comes before it) set as a true minus, every other hyphen kept, so
/// "level shift: -212.6 s/d" turns and "2-second" and "10-30" do not.
/// For core sentences that mix words and figures (#1437); a figure
/// alone takes [`true_minus`].
pub fn figure_minus(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(|c| c.is_ascii_digit());
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let after = digit(i + 1) || (chars.get(i + 1) == Some(&'.') && digit(i + 2));
            let before = i > 0 && chars[i - 1].is_alphanumeric();
            if c == '-' && after && !before {
                '\u{2212}'
            } else {
                c
            }
        })
        .collect()
}

/// A whole number with a comma between each three digits, "28,800": a
/// beat rate or a count as text gives it.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// Each figure's base decimals, with no ± to follow (the math guide's
/// section 11): what [`figure_digits`] starts from.
pub mod base_digits {
    /// Rate, s/d.
    pub const RATE: usize = 1;
    /// Rate p05 to p95, s/d.
    pub const RATE_RANGE: usize = 0;
    /// Amplitude, degrees.
    pub const AMPLITUDE: usize = 0;
    /// Beat error, ms.
    pub const BEAT_ERROR: usize = 2;
    /// Jitter, µs.
    pub const JITTER: usize = 0;
    /// Clock, ppm.
    pub const CLOCK: usize = 1;
    /// Slope of the rate against the amplitude, s/d per degree.
    pub const SLOPE: usize = 2;
    /// Beat rate heard, bph (`timing::MeasuredRate`; Norm on #2223).
    pub const BEAT_RATE_HEARD: usize = 0;
}

/// The decimals a difference within one take takes beyond its figure's
/// place: a trend per hour, a cycle's peak to peak. Both ends share the
/// take's lift angle and sound card clock, so the clock cancels and the
/// lift angle only scales it by a few percent; repeatability sets its
/// limit, not the accuracy that sets [`base_digits`] (Norm on #1470, math
/// guide section 11).
pub const DIFFERENCE_EXTRA_DIGITS: usize = 1;

/// The decimals a within-take difference of a figure written to `base`
/// ([`base_digits`]) is written to: [`DIFFERENCE_EXTRA_DIGITS`] more.
pub fn difference_digits(base: usize) -> usize {
    base + DIFFERENCE_EXTRA_DIGITS
}

/// How many decimals a figure is written to: its place in the math
/// guide's section 11, `base` ([`base_digits`]), whatever its ± (Peter, 12
/// Nov, #1470). The ± measures repeatability only; the lift angle and the
/// sound card's clock limit accuracy to about these places, so a narrow ±
/// adds no decimals (this replaces #510 K3's "decimals follow the ±" for
/// text). `se` is taken so every caller says what it has; it never moves
/// the place.
pub fn figure_digits(_se: Option<f64>, base: usize) -> usize {
    base
}

/// A standard error as every surface writes it after "±": at the figure's
/// place (`digits`, [`base_digits`]), rounded up, and never below one unit
/// of the place (#1470). So an amplitude's 0.3° reads `1`, a rate's
/// 0.04 s/d `0.1`, a beat error's 0.011 ms `0.02`. Rounding an uncertainty
/// up is the safe direction. `None` when it isn't a positive, finite
/// number.
pub fn pm_text(se: f64, digits: usize) -> Option<String> {
    if !(se.is_finite() && se > 0.0) {
        return None;
    }
    let units = 10f64.powi(digits as i32);
    // A ± already at a place (0.1 at 1 decimal) stays there: the
    // tolerance takes up the float error of the scaling, far under a
    // unit.
    let up = (se * units - 1e-9).ceil().max(1.0);
    Some(format!("{:.digits$}", up / units))
}

/// A figure as text at its place (`base`, [`base_digits`], #1470).
/// `signed` writes a rate's or clock's sign, none on a zero
/// ([`signed_text`]); else a zero takes no minus ([`fixed_text`]). `se` is
/// the figure's standard error, if it has one; it never moves the place.
pub fn figure(v: f64, se: Option<f64>, base: usize, signed: bool) -> String {
    let d = figure_digits(se, base);
    if signed {
        signed_text(v, d)
    } else {
        fixed_text(v, d)
    }
}

/// The change from `before` to `after` as a surface that prints both at
/// `digits` decimals prints it: the difference of the two printed figures,
/// so a reader's sum agrees (Norm 268 on #1866). JSON, whose figures are
/// unrounded, keeps the unrounded one.
pub fn printed_change(before: f64, after: f64, digits: usize) -> f64 {
    printed(after, digits) - printed(before, digits)
}

/// `v` as it reads once written to `digits` decimals.
pub(crate) fn printed(v: f64, digits: usize) -> f64 {
    fixed_text(v, digits).parse().unwrap_or(v)
}

/// A figure and, where it has one, its ± after it, each at the figure's
/// place ([`figure`], [`pm_text`]): "+1.2 ± 0.1".
pub fn figure_with_pm(v: f64, se: Option<f64>, base: usize, signed: bool) -> String {
    let pm = se
        .and_then(|e| pm_text(e, base))
        .map_or_else(String::new, |t| format!(" ± {t}"));
    format!("{}{pm}", figure(v, se, base, signed))
}

/// How many significant figures `x` has as written to `digits` decimals
/// ([`fixed_text`]): 302 at 0 decimals has 3, 0.46 at 2 has 2, 0.40 at 2
/// has 2 (a written trailing zero counts). A figure that writes as zero
/// has none.
pub fn significant_figures(x: f64, digits: usize) -> usize {
    let text = fixed_text(x, digits);
    let figures: String = text.chars().filter(char::is_ascii_digit).collect();
    figures.trim_start_matches('0').len()
}

/// The decimals that write `x` to `sig` significant figures, never under
/// one: 1.746 to 2 is 1 ("1.7"), 0.7634 to 2 is 2 ("0.76"), 302.4 to 2 is
/// 0 ("302": a place left of the point is never blanked). The place is
/// read again after rounding, so 0.996 to 2 is "1.0", not "1.00". Math
/// guide section 11: a value worked out from figures keeps as many
/// significant figures as the fewest among them (Peter, 13 Nov, #1576).
pub fn derived_digits(x: f64, sig: usize) -> usize {
    let sig = sig.max(1) as i32;
    let at = |v: f64| {
        if !(v.is_finite() && v != 0.0) {
            return 0;
        }
        (sig - 1 - v.abs().log10().floor() as i32).max(0) as usize
    };
    let d = at(x);
    let rounded: f64 = fixed_text(x, d).parse().unwrap_or(x);
    at(rounded).min(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_number_is_grouped_by_thousands() {
        assert_eq!(grouped(28800), "28,800");
        assert_eq!(grouped(18000), "18,000");
        assert_eq!(grouped(360000), "360,000");
        assert_eq!(grouped(1234567), "1,234,567");
        assert_eq!(grouped(900), "900");
    }

    /// Fixed and signed figures as a screen writes them, held to the
    /// fixture the MCP view's num and signed are tested against too
    /// (figure_texts.test.cjs, #1431).
    #[test]
    fn screen_figures_match_the_views_fixture() {
        let cases: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../tests/fixtures/figure_texts.json")).unwrap();
        assert!(!cases.is_empty());
        for c in cases {
            let v = c["v"].as_f64().unwrap();
            let d = c["digits"].as_u64().unwrap() as usize;
            assert_eq!(
                true_minus(&fixed_text(v, d)),
                c["fixed"].as_str().unwrap(),
                "{v} {d}"
            );
            assert_eq!(
                true_minus(&signed_text(v, d)),
                c["signed"].as_str().unwrap(),
                "{v} {d}"
            );
        }
    }

    #[test]
    fn a_screens_minus_is_a_true_minus() {
        assert_eq!(
            true_minus("-1.2 to -0.4 s/d"),
            "\u{2212}1.2 to \u{2212}0.4 s/d"
        );
        assert_eq!(true_minus("+1.2"), "+1.2");
    }

    #[test]
    fn a_sentences_figures_take_a_true_minus_and_its_words_keep_their_hyphens() {
        let m = '\u{2212}';
        assert_eq!(
            figure_minus("Rate shifts level 1 time: -212.6 s/d, then -.5 and (-3 ms)"),
            format!("Rate shifts level 1 time: {m}212.6 s/d, then {m}.5 and ({m}3 ms)")
        );
        assert_eq!(
            figure_minus("2-second stretches, 10-30 min, beat-error, Ljung-Box, a -"),
            "2-second stretches, 10-30 min, beat-error, Ljung-Box, a -"
        );
        assert_eq!(figure_minus("-1.2 s/d"), format!("{m}1.2 s/d"));
    }

    /// The ± at the figure's place, rounded up, never below one unit of
    /// it (#1470): the acceptance cases 0.3 → 1°, 0.04 → 0.1 s/d and
    /// 0.011 → 0.02 ms.
    #[test]
    fn a_standard_error_is_rounded_up_at_its_figures_place() {
        use base_digits as base;
        assert_eq!(pm_text(0.3, base::AMPLITUDE).as_deref(), Some("1"));
        assert_eq!(pm_text(0.04, base::RATE).as_deref(), Some("0.1"));
        assert_eq!(pm_text(0.011, base::BEAT_ERROR).as_deref(), Some("0.02"));
        // Up, not to the nearest.
        assert_eq!(pm_text(1.2, base::AMPLITUDE).as_deref(), Some("2"));
        assert_eq!(pm_text(0.31, base::RATE).as_deref(), Some("0.4"));
        // One already at the place stays there, float error and all.
        assert_eq!(pm_text(0.1, base::RATE).as_deref(), Some("0.1"));
        assert_eq!(pm_text(0.3, base::RATE).as_deref(), Some("0.3"));
        assert_eq!(pm_text(0.07, base::BEAT_ERROR).as_deref(), Some("0.07"));
        assert_eq!(pm_text(2.0, base::AMPLITUDE).as_deref(), Some("2"));
        // Never under one unit, however small.
        assert_eq!(pm_text(1e-9, base::AMPLITUDE).as_deref(), Some("1"));
        assert_eq!(pm_text(0.0001, base::BEAT_ERROR).as_deref(), Some("0.01"));
        assert_eq!(pm_text(25.04, base::RATE).as_deref(), Some("25.1"));
        assert_eq!(pm_text(0.0, 1), None);
        assert_eq!(pm_text(-0.2, 1), None);
        assert_eq!(pm_text(f64::NAN, 1), None);
        assert_eq!(pm_text(f64::INFINITY, 1), None);
    }

    /// A figure is written at its place whatever its ± (#1470): the
    /// amplitude Peter saw as 148.94° ± 0.01° reads 149° ± 1°.
    #[test]
    fn a_figure_is_written_at_its_place_whatever_its_plus_minus() {
        use base_digits as base;
        for se in [None, Some(0.0001), Some(0.04), Some(0.3), Some(25.0)] {
            assert_eq!(figure_digits(se, 2), 2, "{se:?}");
            assert_eq!(figure(1.234, se, base::RATE, true), "+1.2", "{se:?}");
            assert_eq!(figure(285.37, se, base::AMPLITUDE, false), "285");
            assert_eq!(figure(0.1234, se, base::BEAT_ERROR, false), "0.12");
        }
        assert_eq!(
            figure_with_pm(148.94, Some(0.01), base::AMPLITUDE, false),
            "149 ± 1"
        );
        assert_eq!(
            figure_with_pm(11.43, Some(0.04), base::RATE, true),
            "+11.4 ± 0.1"
        );
        assert_eq!(
            figure_with_pm(0.1234, Some(0.011), base::BEAT_ERROR, false),
            "0.12 ± 0.02"
        );
        assert_eq!(figure(-0.04, Some(0.3), base::RATE, true), "0.0");
        assert_eq!(figure(-0.2, None, base::AMPLITUDE, false), "0");
        // No ±: the value alone.
        assert_eq!(figure_with_pm(3.0, None, base::RATE, true), "+3.0");
        assert_eq!(
            figure_with_pm(3.0, Some(f64::NAN), base::RATE, true),
            "+3.0"
        );
    }

    /// A worked-out value keeps its inputs' fewest significant figures
    /// (math guide section 11, #1576).
    #[test]
    fn significant_figures_flow_through() {
        assert_eq!(significant_figures(302.0, 0), 3);
        assert_eq!(significant_figures(0.46, 2), 2);
        assert_eq!(significant_figures(0.4, 2), 2);
        assert_eq!(significant_figures(0.04, 2), 1);
        assert_eq!(significant_figures(0.0, 2), 0);
        assert_eq!(fixed_text(1.746, derived_digits(1.746, 2)), "1.7");
        assert_eq!(fixed_text(0.7634, derived_digits(0.7634, 2)), "0.76");
        assert_eq!(fixed_text(302.4, derived_digits(302.4, 2)), "302");
        assert_eq!(fixed_text(0.996, derived_digits(0.996, 2)), "1.0");
        assert_eq!(fixed_text(1.0, derived_digits(1.0, 2)), "1.0");
    }

    /// The heard line and its hover, whole, on Norm 149's rows (#2223):
    /// 17,570 at 18,000, a typed 17,570 and 17,571, 18,000 at a typed
    /// 17,570, and 28,800 at ±2 s/d, where the offset is 1 bph and the
    /// percent rounds to 0.0%, so it is left out.
    #[test]
    fn the_heard_line_and_hover_are_whole() {
        use crate::timing::MeasuredRate;
        // The rate a balance at `heard` reads against `set`, s/d.
        let at = |heard: f64, set: u32, se: Option<f64>| {
            let rate = (heard / f64::from(set) - 1.0) * 86_400.0;
            MeasuredRate::of(set, Some(rate), se).expect("a rate")
        };
        let m = at(17_570.0, 18_000, Some(0.5));
        assert_eq!(heard_line_text(&m, 18_000), "Heard 17570 bph · -430 bph");
        assert_eq!(heard_line_short(&m), "Heard 17570 bph");
        assert_eq!(
            heard_hover_text(&m, 18_000),
            "Beat rate heard: 17570 ± 1 bph, from the same beats as the rate. \
             430 bph below the 18000 bph set (2.4%)."
        );
        // Without a ±, the heard rate alone.
        let bare = at(17_570.0, 18_000, None);
        assert!(heard_hover_text(&bare, 18_000).starts_with("Beat rate heard: 17570 bph, from"));
        // A ± past 1 bph: 6 s/d at 18,000 is 1.25 bph, rounded up.
        let wide = at(17_570.0, 18_000, Some(6.0));
        assert!(heard_hover_text(&wide, 18_000).contains("17570 ± 2 bph"));
        // Typed 17,570 on a 17,570 balance: 0, no sign, no second sentence.
        let on = at(17_570.0, 17_570, Some(0.5));
        assert_eq!(heard_line_text(&on, 17_570), "Heard 17570 bph · 0 bph");
        assert_eq!(
            heard_hover_text(&on, 17_570),
            "Beat rate heard: 17570 ± 1 bph, from the same beats as the rate."
        );
        // Typed 17,571: one below.
        let one = at(17_570.0, 17_571, None);
        assert_eq!(heard_line_text(&one, 17_571), "Heard 17570 bph · -1 bph");
        // 18,000 at a typed 17,570: above, with a plus.
        let fast = at(18_000.0, 17_570, None);
        assert_eq!(heard_line_text(&fast, 17_570), "Heard 18000 bph · +430 bph");
        assert!(
            heard_hover_text(&fast, 17_570).ends_with("430 bph above the 17570 bph set (2.4%).")
        );
        // 28,800 at +2 and −2 s/d: ±1 bph, 0.007%, so no percent.
        for (rate, line, words) in [
            (
                2.0,
                "Heard 28801 bph · +1 bph",
                "1 bph above the 28800 bph set.",
            ),
            (
                -2.0,
                "Heard 28799 bph · -1 bph",
                "1 bph below the 28800 bph set.",
            ),
        ] {
            let m = MeasuredRate::of(28_800, Some(rate), None).expect("a rate");
            assert_eq!(heard_line_text(&m, 28_800), line);
            assert!(heard_hover_text(&m, 28_800).ends_with(words), "{rate}");
        }
        // 28,800 at +1.2 s/d rounds to 0 bph: no second sentence.
        let near = MeasuredRate::of(28_800, Some(1.2), None).expect("a rate");
        assert_eq!(heard_line_text(&near, 28_800), "Heard 28800 bph · 0 bph");
        assert!(!heard_hover_text(&near, 28_800).contains("set"));
    }
}
