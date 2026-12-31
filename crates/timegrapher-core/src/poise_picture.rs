//! The Dynamic Poise picture (#1474, #1729): the rate by the hour at the
//! top, drawn along a line (Plot) or round a watch face (Dial), with the
//! same points, wave, mean and words on every surface. The app's pane,
//! the MCP view and any other surface draw this; none works out its own
//! scale or writes its own words.

use crate::figure_text::{base_digits, signed_text, true_minus};
use crate::poise::{self, PoiseFit};
use crate::position_names::{hour_short_in, PositionNames};
use crate::session::{Position, Reading};
use serde::Serialize;

/// The test's name, as its pane is headed on every surface.
pub const TITLE: &str = "Dynamic Poise";
/// The plot's across axis: the hour at the top.
pub const HOUR_AXIS: &str = "Hour at the top";
/// How long a surface that turns the Dial to a new stop takes to ease
/// it there, seconds: Hugh's spec on #1993, about 300 ms, long enough to
/// see which way it turns, short enough not to hold the eye.
pub const DIAL_TURN_S: f64 = 0.3;
/// What the dial's top right says.
pub const DIAL_KEY: &str = "Further out = faster, s/d";
/// The key's row for the fitted wave.
pub const WAVE_KEY: &str = "Fitted wave";
/// The steps the wave is cut into for the scale, and for a surface that
/// draws it from [`Picture::wave`].
pub const WAVE_STEPS: usize = 120;

/// The key's row for the measured points: "Upright positions (8)".
pub fn points_key(n: usize) -> String {
    format!("Upright positions ({n})")
}

/// The plot's across axis in Hour Down, which names each stop by the
/// hour at the bottom (Hugh on #2940).
pub const HOUR_AXIS_DOWN: &str = "Hour at the bottom";

/// The plot's across axis as `names` names the hours: [`HOUR_AXIS`], or
/// [`HOUR_AXIS_DOWN`] in Hour Down.
pub fn hour_axis_in(names: PositionNames) -> &'static str {
    match names {
        PositionNames::HourDown => HOUR_AXIS_DOWN,
        _ => HOUR_AXIS,
    }
}

/// How far round from a stop's hour at the top the Dial draws the stop,
/// its point and its name, degrees, as `names` names the stops: 0, at the
/// hour at the top; in Hour Down, which names each stop by the hour at the
/// bottom, half a turn, at that hour, so the stop being measured is marked
/// at the bottom of the watch (#3014).
pub fn dial_from_top_in(names: PositionNames) -> f64 {
    match names {
        PositionNames::HourDown => 180.0,
        _ => 0.0,
    }
}

/// Which end of the turned Dial the stop being measured is marked at, as
/// `names` names the stops: "top", or "bottom" in Hour Down (#3014).
pub fn dial_end_in(names: PositionNames) -> &'static str {
    match names {
        PositionNames::HourDown => "bottom",
        _ => "top",
    }
}

/// The Dial's menu item that turns it back to 12H at the top, and its
/// hover, as `names` names the stops: "Turn to 12H at the Top", or in
/// Hour Down, where 12H at the top is 6 Down, "Turn to 6 Down" (#3014,
/// #3137).
pub fn dial_back_in(names: PositionNames) -> (String, String) {
    let twelve = hour_short_in(0.0, names);
    let (title, hover) = match names {
        PositionNames::HourDown => (twelve.clone(), twelve),
        _ => (
            format!("{twelve} at the Top"),
            format!("{twelve} at the top"),
        ),
    };
    (
        format!("Turn to {title}"),
        format!(
            "Turn the dial back to {hover}; it turns to the stop again when the next one is \
             measured"
        ),
    )
}

/// The fastest hour's name over its line: "Fastest 3H".
pub fn fastest_name(deg: f64) -> String {
    fastest_name_in(deg, PositionNames::Crown)
}

/// [`fastest_name`] as `names` names the hours: "Fastest 3H", or
/// "Fastest 9 Down" in Hour Down (#2940).
pub fn fastest_name_in(deg: f64, names: PositionNames) -> String {
    format!("Fastest {}", hour_short_in(deg, names))
}

/// The table's Average row's name, its rate in the cell beside it, and
/// the picture's: "Average" in every test (Hugh on #2128).
pub const AVERAGE: &str = "Average";

/// The average's name on the picture, with its rate: "Average +1.2".
pub fn mean_name(mean: f64) -> String {
    format!(
        "{AVERAGE} {}",
        true_minus(&signed_text(mean, base_digits::RATE))
    )
}

/// Each measured upright position of `readings`: (hour at the top in
/// degrees, rate s/d, its ±), the points a picture draws.
pub fn points(readings: &[Reading]) -> Vec<(f64, f64, Option<f64>)> {
    readings
        .iter()
        .filter_map(|r| poise::point(r.position, &r.measurement))
        .map(|p| (p.angle_deg, p.rate_s_per_day, p.rate_se))
        .collect()
}

/// The hour the Dial turns to the top at rest (#1993): the upright stop
/// last read in `readings`, as the watch is seen in the stand with the
/// dial facing you, degrees clockwise from 12H; none when no upright stop
/// is read, and the dial keeps 12H at the top.
pub fn rest_top_deg(readings: &[Reading]) -> Option<f64> {
    rest_top_deg_heard(readings, &[], &[])
}

/// Whether a stretch measured for `measured_s` seconds (past its settle,
/// less what is masked) is read for the Dial to rest at: at least
/// [`POSITION_MIN_S`], as the app's table reads a position. The one test
/// of "read" for the Dial's rest, on a session's readings (the MCP view)
/// and on the app's stretches heard alike (Max 130).
///
/// [`POSITION_MIN_S`]: crate::session::POSITION_MIN_S
pub fn read_for_rest(measured_s: f64) -> bool {
    crate::session::holds_reading(measured_s, crate::session::POSITION_MIN_S)
}

/// [`rest_top_deg`] for a take whose readings are in table order, one
/// row a position: of the stretches `heard` (position, settled start and
/// end, seconds), the upright one last heard that was read itself, long
/// enough past what is `masked` ([`POSITION_MIN_S`]) and its position
/// read in `readings` ([`read_for_rest`]). A stop cut short is passed over even where the
/// same stop was read earlier (Norm 158, Max 130). With nothing `heard`,
/// as `readings` are in turn, each measured long enough to count.
///
/// [`POSITION_MIN_S`]: crate::session::POSITION_MIN_S
pub fn rest_top_deg_heard(
    readings: &[Reading],
    heard: &[(Position, f64, f64)],
    masked: &[(f64, f64)],
) -> Option<f64> {
    if heard.is_empty() {
        return readings
            .iter()
            .rev()
            .filter(|r| read_for_rest(r.measurement.measured_s()))
            .find_map(|r| r.position.top_deg());
    }
    let mut heard = heard.to_vec();
    heard.sort_by(|a, b| a.1.total_cmp(&b.1));
    heard
        .iter()
        .rev()
        .filter(|&&(p, a, b)| {
            read_for_rest(crate::session::settled_s(masked, a, b))
                && readings.iter().any(|r| r.position == p)
        })
        .find_map(|(p, _, _)| p.top_deg())
}

/// The table's Average over the upright positions of `readings`, s/d (core
/// `sourced_indices_over`, repeat readings of a position averaged first).
fn average(readings: &[Reading]) -> Option<f64> {
    let figures = crate::text_report::figures(readings);
    crate::session::sourced_indices_over(None, &figures, &Position::UPRIGHT).x
}

/// The table's Average as a line on the picture, s/d: only where the
/// stops go evenly round the dial ([`poise::even`]), for elsewhere it is
/// not the middle of the wave drawn with it (#2126).
pub fn mean(readings: &[Reading]) -> Option<f64> {
    average(readings).filter(|_| poise::even(&poise::reading_points(readings)))
}

/// The rates a picture must hold: each point's ± ends, and the wave.
fn held(points: &[(f64, f64, Option<f64>)], fit: Option<&PoiseFit>) -> Vec<f64> {
    let mut v: Vec<f64> = Vec::new();
    for &(_, r, se) in points {
        let e = se.unwrap_or(0.0);
        v.extend([r - e, r + e]);
    }
    if let Some(f) = fit {
        v.extend(f.curve(WAVE_STEPS).into_iter().map(|(_, r)| r));
    }
    v
}

/// The least span of the rate scale, s/d: one stop, or a few that agree
/// closely, is drawn on a scale this wide about their middle, not one
/// blown up around a single rate (Peter, 2026-11-18: one stop drew rings
/// from −33.82 to −33.94 s/d). A once-round wave worth stating is several
/// s/d each way, so it still fills the picture. The same
/// least span as the Positions plots' rate axis, one source.
pub const LEAST_SPAN_S_PER_DAY: f64 = crate::position_line::LEAST_SPAN_S_PER_DAY;

/// The rate scale, [lo, hi, step]: [`range`] widened about its middle to
/// at least [`LEAST_SPAN_S_PER_DAY`] and rounded to whole steps; ±1 s/d
/// before any rate.
pub fn scale(points: &[(f64, f64, Option<f64>)], fit: Option<&PoiseFit>) -> (f64, f64, f64) {
    scale_of(&[(points, fit)])
}

/// One test as a picture draws it: its points (hour at the top in
/// degrees, rate s/d, its ±) and its fit.
pub type Drawn<'a> = (&'a [(f64, f64, Option<f64>)], Option<&'a PoiseFit>);

/// [`scale`] over several tests drawn at one scale, each its points and
/// fit: two waves set against each other (#2672).
pub fn scale_of(tests: &[Drawn<'_>]) -> (f64, f64, f64) {
    let all: Vec<f64> = tests
        .iter()
        .flat_map(|(points, fit)| held(points, *fit))
        .collect();
    let Some((lo, hi)) = crate::chart_scale::data_range(&all) else {
        return crate::chart_scale::round_ends(-1.0, 1.0);
    };
    let (lo, hi) = if hi - lo < LEAST_SPAN_S_PER_DAY {
        let mid = (lo + hi) / 2.0;
        let half = LEAST_SPAN_S_PER_DAY / 2.0;
        (mid - half, mid + half)
    } else {
        (lo, hi)
    };
    crate::chart_scale::round_ends(lo, hi)
}

/// A two-test table's column group heading: the test's amplitude range
/// over its upright positions, "156–176°" ([`poise::range_text`]), or
/// [`NO_AMPLITUDE`] before any has one (#2672, Hugh 79's spec).
pub fn amplitude_heading(readings: &[Reading]) -> String {
    let amps: Vec<f64> = readings
        .iter()
        .filter_map(|r| poise::point(r.position, &r.measurement))
        .filter_map(|p| p.amplitude_deg)
        .collect();
    let lo = amps.iter().copied().reduce(f64::min);
    let hi = amps.iter().copied().reduce(f64::max);
    match lo.zip(hi) {
        Some((lo, hi)) => format!("{}°", poise::range_text(lo, hi)),
        None => NO_AMPLITUDE.to_string(),
    }
}

/// A two-test table's heading for a test with no amplitude yet.
pub const NO_AMPLITUDE: &str = "No amplitude yet";

/// A kept test as Compare With lists it, longest first, each shorter
/// for a narrow toolbar (#2672, Hugh 79's spec): "2026-11-29 10.02 · 8
/// positions · 258–268°", then the take's name alone, then its time
/// alone ("10.02"). Before the take is read, `readings` is None and the
/// name stands for the first.
pub fn test_labels(name: &str, readings: Option<&[Reading]>) -> [String; 3] {
    let full = match readings {
        Some(r) => {
            let n = points(r).len();
            let mut s = format!("{name} · {n} position{}", if n == 1 { "" } else { "s" });
            let range = amplitude_heading(r);
            if range != NO_AMPLITUDE {
                s.push_str(&format!(" · {range}"));
            }
            s
        }
        None => name.to_string(),
    };
    let time = name.rsplit(' ').next().unwrap_or(name).to_string();
    [full, name.to_string(), time]
}

/// One measured upright position.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dot {
    /// The hour at the top, degrees from 12H.
    pub angle_deg: f64,
    /// Its stop's code: "12H", "1H30".
    pub code: &'static str,
    pub rate_s_per_day: f64,
    pub rate_se: Option<f64>,
    /// Its rate with its ± and unit, for a hover: "+2.0 ± 0.3 s/d".
    pub text: String,
    /// The same bare, for a table cell under the Rate's unit: "+2.0 ± 0.3".
    pub figure: String,
}

/// A named line: the mean, or the fastest hour.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Named {
    /// The rate (the mean) or the hour at the top (the fastest), degrees.
    pub at: f64,
    /// The fastest hour's rate, where the line ends; the mean's rate.
    pub rate_s_per_day: f64,
    pub name: String,
    /// The rate bare, for a table cell under the Rate's unit: "−1.9".
    pub figure: String,
}

/// What a surface draws for one state of wind's upright readings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Picture {
    pub points: Vec<Dot>,
    /// Core's fitted wave at [`WAVE_STEPS`] + 1 angles, [deg, rate]; empty
    /// until it is fitted.
    pub wave: Vec<[f64; 2]>,
    /// The fastest hour, named once the wave is clear of the noise.
    pub fastest: Option<Named>,
    /// Where the labels sit clear of the wave: the slowest hour, degrees.
    pub slowest_deg: Option<f64>,
    /// The table's Average over the upright positions, drawn with the wave
    /// where it is the wave's middle ([`mean`]).
    pub mean: Option<Named>,
    /// The table's Average row's rate, bare: "−1.9".
    pub average: Option<String>,
    /// The rate scale: [lo, hi, step], in `unit`.
    pub axis: [f64; 3],
    pub unit: &'static str,
    /// The key's rows: the points, then the wave once fitted.
    pub key: Vec<String>,
    /// The heavy spot's row for the facts box once there is a fit.
    pub heavy: Option<(String, String)>,
    /// The upright stops' hours round the face, [deg, code], 45° apart
    /// from 12H.
    pub hours: Vec<(f64, &'static str)>,
    /// The pane's title ([`TITLE`]), the across axis's name, the dial's
    /// key and the table's Average row's name ([`AVERAGE`]).
    pub title: &'static str,
    pub hour_axis: &'static str,
    pub dial_key: &'static str,
    /// The hour the Dial turns to the top at rest: the upright stop last
    /// read, degrees from 12H ([`rest_top_deg`], #1993); none, 12H at the
    /// top, when no upright stop is read.
    pub top_deg: Option<f64>,
    pub mean_title: &'static str,
    /// The measure the picture draws, as its column and chart are titled:
    /// "Rate".
    pub rate_title: &'static str,
}

/// The picture of `readings`' upright positions and their `fit`.
pub fn picture(readings: &[Reading], fit: Option<&PoiseFit>) -> Picture {
    let raw = points(readings);
    let (lo, hi, step) = scale(&raw, fit);
    let dots = raw
        .iter()
        .map(|&(angle_deg, rate, se)| Dot {
            angle_deg,
            code: crate::poise::hour_code(angle_deg),
            rate_s_per_day: rate,
            rate_se: se,
            text: dot_text(rate, se),
            figure: dot_figure(rate, se),
        })
        .collect();
    let figure = |x: f64| true_minus(&signed_text(x, base_digits::RATE));
    let mean = fit.and_then(|_| mean(readings)).map(|x| Named {
        at: x,
        rate_s_per_day: x,
        name: mean_name(x),
        figure: figure(x),
    });
    let mut key = Vec::new();
    if !raw.is_empty() {
        key.push(points_key(raw.len()));
        if fit.is_some() {
            key.push(WAVE_KEY.to_string());
        }
    }
    Picture {
        points: dots,
        wave: fit.map_or_else(Vec::new, |f| {
            f.curve(WAVE_STEPS)
                .into_iter()
                .map(|(d, r)| [d, r])
                .collect()
        }),
        fastest: fit.filter(|f| f.wave_clear).map(|f| {
            let (deg, rate) = f.fastest();
            Named {
                at: deg,
                rate_s_per_day: rate,
                name: fastest_name(deg),
                figure: true_minus(&signed_text(rate, base_digits::RATE)),
            }
        }),
        slowest_deg: fit.map(|f| f.slowest().0),
        mean,
        average: fit.and_then(|_| average(readings)).map(figure),
        axis: [lo, hi, step],
        unit: crate::position_line::unit_of(crate::steadiness::SeriesKind::Rate),
        key,
        heavy: fit.map(PoiseFit::heavy_spot_row),
        hours: hours(),
        title: TITLE,
        hour_axis: HOUR_AXIS,
        dial_key: DIAL_KEY,
        top_deg: rest_top_deg(readings),
        mean_title: AVERAGE,
        rate_title: crate::steadiness::SeriesKind::Rate.title(),
    }
}

/// The upright stops round the face, 12H first.
pub fn hours() -> Vec<(f64, &'static str)> {
    let step = 360.0 / Position::UPRIGHT.len() as f64;
    (0..Position::UPRIGHT.len())
        .map(|i| {
            let deg = i as f64 * step;
            (deg, poise::hour_code(deg))
        })
        .collect()
}

/// A point's rate with its ± where it has one, and its unit.
fn dot_text(rate: f64, se: Option<f64>) -> String {
    format!("{} s/d", dot_figure(rate, se))
}

/// A point's rate bare, with its ± where it has one: "+2.0 ± 0.3".
fn dot_figure(rate: f64, se: Option<f64>) -> String {
    let r = true_minus(&signed_text(rate, base_digits::RATE));
    match se {
        Some(e) => format!(
            "{r} ± {}",
            crate::figure_text::fixed_text(e, base_digits::RATE)
        ),
        None => r,
    }
}

#[cfg(test)]
mod tests {

    /// Hour Down alone draws each stop on the Dial half a turn from its
    /// hour at the top, at the hour that names it, and marks the stop
    /// being measured at the bottom (#3014); the other names as before.
    #[test]
    fn the_dial_draws_a_stop_at_the_hour_that_names_it() {
        for names in PositionNames::ALL {
            let (off, end) = (dial_from_top_in(names), dial_end_in(names));
            if names == PositionNames::HourDown {
                assert_eq!((off, end), (180.0, "bottom"));
                // 3 Down, 9H at the top: drawn at 3H, the hour down.
                let at = (Position::H9.top_deg().unwrap() + off).rem_euclid(360.0);
                assert_eq!(
                    hour_short_in(Position::H9.top_deg().unwrap(), names),
                    "3 Down"
                );
                assert_eq!(at, 90.0);
            } else {
                assert_eq!((off, end), (0.0, "top"), "{names:?}");
            }
        }
        assert_eq!(
            dial_back_in(PositionNames::HourDown),
            (
                "Turn to 6 Down".to_string(),
                "Turn the dial back to 6 Down; it turns to the stop again when the next one is \
                 measured"
                    .to_string()
            )
        );
        assert_eq!(
            dial_back_in(PositionNames::Crown).0,
            "Turn to 12H at the Top"
        );
        assert_eq!(
            dial_back_in(PositionNames::HourUp).0,
            "Turn to 12H at the Top"
        );
    }

    /// One stop, or a few close together, is drawn on a scale at least
    /// [`LEAST_SPAN_S_PER_DAY`] wide about them, never a tenth of a second
    /// a day blown up across the picture (Peter's one stop, 2026-11-18).
    #[test]
    fn one_stop_is_drawn_on_a_scale_of_some_seconds() {
        let (lo, hi, step) = scale(&[(90.0, -33.88, Some(0.02))], None);
        assert!(hi - lo >= LEAST_SPAN_S_PER_DAY, "{lo}..{hi}");
        assert!(lo < -33.88 && hi > -33.88, "{lo}..{hi}");
        assert!(step >= 1.0, "a whole s/d step or more: {step}");
        // Widened about the points' middle, not from one end (Trevor on
        // #1964): the scale's middle within a step of theirs.
        for pts in [
            vec![(90.0, -33.88, Some(0.02))],
            vec![(0.0, 8.22, None), (180.0, 8.32, None)],
        ] {
            let (lo, hi, step) = scale(&pts, None);
            let mid = pts.iter().map(|p| p.1).sum::<f64>() / pts.len() as f64;
            assert!(
                ((lo + hi) / 2.0 - mid).abs() <= step,
                "{lo}..{hi} about {mid}"
            );
        }
        // Spread wider than the least span: its own range, as before.
        let wide = [(0.0, -20.0, None), (180.0, 10.0, None)];
        let (lo, hi, _) = scale(&wide, None);
        assert_eq!((lo, hi), (-30.0, 20.0), "its own range, rounded");
    }

    use super::*;

    #[test]
    fn the_words_are_the_apps() {
        assert_eq!(points_key(8), "Upright positions (8)");
        assert_eq!(fastest_name(90.0), "Fastest 3H");
        assert_eq!(mean_name(-1.24), "Average \u{2212}1.2");
        assert_eq!(dot_text(2.0, Some(0.3)), "+2.0 ± 0.3 s/d");
        let codes: Vec<&str> = hours().into_iter().map(|h| h.1).collect();
        assert_eq!(
            codes,
            ["12H", "1H30", "3H", "4H30", "6H", "7H30", "9H", "10H30"]
        );
    }

    #[test]
    fn the_scale_holds_each_point_and_its_spread() {
        let (lo, hi, _) = scale(&[(0.0, 5.0, Some(2.0)), (45.0, -4.0, None)], None);
        assert!(lo <= -4.0 && hi >= 7.0, "{lo} {hi}");
        assert_eq!(scale(&[], None), crate::chart_scale::round_ends(-1.0, 1.0));
    }

    #[test]
    fn the_eight_dots_carry_their_stops_codes_from_9h() {
        let readings: Vec<Reading> = Position::UPRIGHT
            .iter()
            .map(|&p| upright(p, 1.0, Some(280.0)))
            .collect();
        let points = picture(&readings, None).points;
        let codes: Vec<&str> = points.iter().map(|d| d.code).collect();
        let wanted: Vec<&str> = Position::UPRIGHT.iter().map(|p| p.code()).collect();
        assert_eq!(codes, wanted);
        assert_eq!(codes[0], "9H");
        for (dot, p) in points.iter().zip(Position::UPRIGHT) {
            assert_eq!(Some(dot.angle_deg), p.top_deg(), "{}", dot.code);
        }
    }

    /// An upright reading at `position` with `amp`.
    fn upright(position: Position, rate: f64, amp: Option<f64>) -> Reading {
        let s = crate::scenarios::steady_red(330.0, 0.0, 7);
        let log = crate::scenarios::beat_log(&s, 7);
        let mut m = crate::session::measure(&log, None, 0.0, log.duration_s);
        m.rate_s_per_day = Some(rate);
        m.amplitude_deg = amp;
        Reading {
            label: String::new(),
            position,
            wind_h: None,
            date: None,
            notes: None,
            duration_s: log.duration_s,
            bph: 28_800,
            bph_set: None,
            bph_set_from: None,
            run: None,
            complication: None,
            measurement: m,
            cycles: Vec::new(),
            shape: None,
            reference: None,
            temperature: None,
        }
    }

    /// Compare With's label and each shorter one; a test with no
    /// amplitude is named without a range, and one not read yet by its
    /// name.
    #[test]
    fn a_kept_test_is_labelled_by_its_name_positions_and_range() {
        let up = Position::UPRIGHT;
        let read = [
            upright(up[0], 1.0, Some(258.4)),
            upright(up[1], 2.0, Some(267.6)),
            upright(Position::CH, 2.0, Some(300.0)),
        ];
        let name = "2026-11-29 10.02";
        assert_eq!(
            test_labels(name, Some(&read)),
            [
                "2026-11-29 10.02 · 2 positions · 258–268°".to_string(),
                name.to_string(),
                "10.02".to_string()
            ]
        );
        assert_eq!(amplitude_heading(&read), "258–268°");
        let bare = [upright(up[0], 1.0, None)];
        assert_eq!(
            test_labels(name, Some(&bare))[0],
            "2026-11-29 10.02 · 1 position"
        );
        assert_eq!(amplitude_heading(&bare), NO_AMPLITUDE);
        assert_eq!(test_labels(name, None)[0], name);
    }

    /// Five stops on one side draw their wave with no average line, which
    /// is not its middle; the table's Average stays. All eight draw both
    /// (#2126, on its own watch).
    #[test]
    fn the_average_is_drawn_only_where_the_stops_go_evenly_round() {
        use Position::*;
        let read = |stops: &[(Position, f64)]| -> Vec<Reading> {
            stops.iter().map(|&(p, r)| upright(p, r, None)).collect()
        };
        let five = [
            (H9, 40.3),
            (H7h30, 42.6),
            (H6, 63.3),
            (H4h30, 52.3),
            (H3, -13.1),
        ];
        let all = Position::UPRIGHT.map(|p| {
            let known = five.iter().find(|s| s.0 == p);
            (p, known.map_or(0.0, |s| s.1))
        });
        for (stops, line, average) in [(&five[..], false, "+37.1"), (&all[..], true, "+23.2")] {
            let readings = read(stops);
            let fit = poise::shown_fit(readings.iter().map(|r| (r.position, &r.measurement)));
            let p = picture(&readings, fit.as_ref());
            assert!(!p.wave.is_empty());
            assert_eq!(p.mean.is_some(), line, "{average}");
            assert_eq!(p.average.as_deref(), Some(average));
            assert_eq!(picture(&readings, None).average, None);
        }
    }

    /// Two tests drawn together share one scale that holds both.
    #[test]
    fn two_tests_share_a_scale_that_holds_both() {
        let a = [(0.0, 5.0, Some(2.0))];
        let b = [(90.0, -9.0, None)];
        let (lo, hi, _) = scale_of(&[(&a, None), (&b, None)]);
        assert!(lo <= -9.0 && hi >= 7.0, "{lo} {hi}");
        assert_eq!(scale_of(&[(&a, None)]), scale(&a, None));
        assert_eq!(scale_of(&[]), crate::chart_scale::round_ends(-1.0, 1.0));
    }

    #[test]
    fn nothing_measured_draws_an_empty_picture() {
        let p = picture(&[], None);
        assert!(p.points.is_empty() && p.wave.is_empty() && p.key.is_empty());
        assert!(p.mean.is_none() && p.fastest.is_none() && p.heavy.is_none());
        assert_eq!(p.top_deg, None);
    }

    /// At rest the Dial turns to the upright stop last read, never a flat
    /// one after it, and keeps 12H at the top with none read (#1993).
    #[test]
    fn at_rest_the_dial_turns_to_the_upright_stop_last_read() {
        let read = [
            upright(Position::H9, 1.0, None),
            upright(Position::H7h30, 2.0, None),
            upright(Position::CH, 3.0, None),
        ];
        assert_eq!(rest_top_deg(&read), Position::H7h30.top_deg());
        assert_eq!(picture(&read, None).top_deg, Some(225.0));
        assert_eq!(rest_top_deg(&read[..1]), Some(270.0));
        assert_eq!(rest_top_deg(&read[2..]), None);
    }

    /// Read in table order, the stop last heard is the one the Dial rests
    /// at; one heard last but too short to read is passed over (Norm 158).
    #[test]
    fn at_rest_the_dial_turns_to_the_stop_last_heard_that_was_read() {
        // Heard 7H30 then 9H; the table gives them 9H first.
        let read = [
            upright(Position::H9, 1.0, None),
            upright(Position::H7h30, 2.0, None),
        ];
        let heard = [(Position::H7h30, 0.0, 60.0), (Position::H9, 80.0, 140.0)];
        assert_eq!(rest_top_deg_heard(&read, &heard, &[]), Some(270.0));
        // Heard 9H, then 3H for 6 s: only 9H read.
        let short = [(Position::H9, 0.0, 60.0), (Position::H3, 80.0, 86.0)];
        assert_eq!(rest_top_deg_heard(&read[..1], &short, &[]), Some(270.0));
        // Heard 3H, 9H, then 3H again cut short: 3H was read, but not
        // that last time, so 9H (Max 130).
        let read = [
            upright(Position::H3, 1.0, None),
            upright(Position::H9, 2.0, None),
        ];
        let again = [
            (Position::H3, 0.0, 60.0),
            (Position::H9, 80.0, 140.0),
            (Position::H3, 160.0, 165.0),
        ];
        assert_eq!(rest_top_deg_heard(&read, &again, &[]), Some(270.0));
        // Long enough, but masked down below the least: passed over too.
        let long = [(Position::H9, 0.0, 60.0), (Position::H3, 80.0, 100.0)];
        assert_eq!(rest_top_deg_heard(&read, &long, &[]), Some(90.0));
        assert_eq!(
            rest_top_deg_heard(&read, &long, &[(82.0, 95.0)]),
            Some(270.0)
        );
        assert_eq!(rest_top_deg_heard(&[], &again, &[]), None);
        assert_eq!(rest_top_deg_heard(&read, &[], &[]), rest_top_deg(&read));
    }

    /// A last stretch of 25 s, 5 s left past its settle: the session file
    /// gives it a reading of its own, but the Dial rests at the stop
    /// before it, in the picture as in the app's stretches heard (Max 130
    /// at df57848).
    #[test]
    fn a_last_stretch_measured_under_the_least_is_passed_over_alike() {
        let mut short = upright(Position::H3, 5.0, None);
        short.measurement.start_s = 220.0;
        short.measurement.end_s = 225.0;
        short.measurement.masked_s = 0.0;
        let read = [
            upright(Position::H3, 1.0, None),
            upright(Position::H9, 2.0, None),
            short,
        ];
        assert_eq!(rest_top_deg(&read), Some(270.0));
        assert_eq!(picture(&read, None).top_deg, Some(270.0));
        let heard = [
            (Position::H3, 20.0, 40.0),
            (Position::H9, 180.0, 200.0),
            (Position::H3, 220.0, 225.0),
        ];
        assert_eq!(rest_top_deg_heard(&read, &heard, &[]), Some(270.0));
        assert!(read_for_rest(crate::session::POSITION_MIN_S));
        assert!(!read_for_rest(5.0));
    }
}
