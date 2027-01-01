//! Only a take's 10 s clock lines measure its sound card: the lines of its
//! first 3 s and the one at Stop are blocks as they came, and late ones
//! there tilted a short log (#4851).

use timegrapher_core::breaks::Break;
use timegrapher_core::clock::{self, parse_log, ClockFit, FEW_ENTRIES};
use timegrapher_core::take;

/// A 109 s take's log, its first two lines 7 and 4 ms late and the one at
/// Stop 21 ms, from a card on time.
const LATE_START: &str = "unix_s,frames
1798784257.244383910,4800
1798784257.841662172,33600
1798784258.737534182,76800
1798784266.737209723,460800
1798784269.937580779,614400
1798784287.537216090,1459200
1798784297.137482423,1920000
1798784305.137497663,2304000
1798784314.737191921,2764800
1798784319.537266475,2995200
1798784333.937196505,3686400
1798784340.337274296,3993600
1798784353.137869147,4608000
1798784366.258123528,5236800
";

/// The lines the recorder writes over a take of `n` whole 10 s and one
/// block more, on a card `ppm` fast: three in the first 3 s, `n` 10 s
/// lines, and Stop's. Each `late` ms late, by its audio seconds.
fn lines(n: usize, ppm: f64, late: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
    let ten = (0..n).map(|i| 11.0 + 10.0 * i as f64);
    [0.1, 1.1, 2.1]
        .into_iter()
        .chain(ten)
        .chain([4.0 + 10.0 * n as f64])
        .map(|x| (x, 1.79e9 + x * clock::card_scale(ppm) + late(x) / 1e3))
        .collect()
}

/// As a `clock.csv` at 48 kHz.
fn csv(pairs: &[(f64, f64)]) -> String {
    let line = |q: &(f64, f64)| format!("{:.9},{:.0}\n", q.1, q.0 * 48_000.0);
    "unix_s,frames\n".to_string() + &pairs.iter().map(line).collect::<String>()
}

#[test]
fn late_lines_at_a_takes_ends_do_not_tilt_its_clock() {
    let pairs = parse_log(LATE_START, 48_000, 2).unwrap();
    let fit = ClockFit::for_rates(&pairs).unwrap();
    assert!(fit.corrects(), "{fit:?}");
    assert!(fit.ppm.abs() < 3.0, "{} ppm", fit.ppm);
    assert_eq!((fit.points, fit.rejected), (10, 0));

    // 3 min on a card 20 ppm fast, 5 ms late for the first 5 s; and the
    // same with Stop's line 20 ms late.
    for stop_ms in [0.0, 20.0] {
        let late = |x: f64| match x {
            x if x < 5.0 => 5.0,
            x if x > 172.0 => stop_ms,
            _ => 0.0,
        };
        let fit = ClockFit::for_rates(&lines(17, 20.0, late)).unwrap();
        assert!(fit.corrects(), "{fit:?}");
        assert!((fit.ppm - 20.0).abs() < 1.0, "{} ppm", fit.ppm);
    }
}

/// A pause in the middle parts the log, or has the fit made again where it
/// is too short to show: the late lines at the start still don't count.
#[test]
fn late_lines_at_the_start_do_not_tilt_a_paused_takes_clock() {
    for gap_s in [0.3, 30.0] {
        let mut pairs = lines(17, 20.0, |x| if x < 5.0 { 5.0 } else { 0.0 });
        for q in pairs.iter_mut().filter(|q| q.0 > 60.0) {
            q.1 += gap_s;
        }
        let mut fit = ClockFit::for_rates(&pairs).unwrap();
        let audio_s = 60.0;
        fit.place_breaks(&[Break { audio_s, gap_s }]);
        assert!(fit.corrects(), "{gap_s} s: {fit:?}");
        assert!((fit.ppm - 20.0).abs() < 1.0, "{gap_s} s: {} ppm", fit.ppm);
        assert_eq!(fit.breaks.len(), 1, "{fit:?}");
    }
}

/// The lines at the ends don't make up the number a correction needs.
#[test]
fn a_take_needs_ten_of_its_10_s_lines_to_be_corrected() {
    let read = |n, known| {
        let log = csv(&lines(n, 20.0, |_| 0.0));
        let took = 4.0 + 10.0 * n as f64;
        let fit = take::clock(Some(&log), 48_000, 2, None, known, took);
        fit.unwrap().unwrap()
    };
    let nine = read(9, None);
    assert!(!nine.corrects() && nine.ppm == 0.0, "{nine:?}");
    let held = nine.withheld.unwrap();
    assert_eq!((held.reason, held.points), (FEW_ENTRIES, 9));
    let kept = read(9, Some(-7.0));
    assert!(kept.corrects() && kept.ppm == -7.0, "{kept:?}");
    for known in [None, Some(-7.0)] {
        let ten = read(10, known);
        assert!(ten.withheld.is_none(), "{ten:?}");
        assert!((ten.ppm - 20.0).abs() < 0.1, "{ten:?}");
    }
}

/// A take with too few 10 s lines for a line through them is read whole
/// for its breaks, and never corrects, however many lines its start has.
#[test]
fn a_take_without_10_s_lines_still_has_a_clock() {
    for n in 0..3 {
        let fit = ClockFit::for_rates(&lines(n, 20.0, |_| 0.0)).unwrap();
        assert_eq!(fit.withheld.unwrap().reason, FEW_ENTRIES, "{n}");
    }
    let many: Vec<_> = (0..12).map(|i| 0.2 * i as f64).collect();
    let many: Vec<_> = many.iter().map(|x| (*x, 1.79e9 + x)).collect();
    let fit = ClockFit::for_rates(&many).unwrap();
    assert_eq!(fit.withheld.unwrap().reason, FEW_ENTRIES);
}

/// A break in the first 3 s and one between the last 10 s line and Stop
/// are found, placed where the take lists them and as long as they were,
/// and don't move the rate.
#[test]
fn breaks_at_a_takes_ends_are_found_and_placed() {
    let end_s = 174.0;
    for (at, lost_s) in [(1.5, 60.0), (172.5, 60.0), (1.5, 0.7), (172.5, 0.7)] {
        let mut pairs = lines(17, 20.0, |_| 0.0);
        assert_eq!(pairs[pairs.len() - 1].0, end_s);
        for q in pairs.iter_mut().filter(|q| q.0 > at) {
            q.1 += lost_s;
        }
        let mut fit = ClockFit::for_rates(&pairs).unwrap();
        let what = format!("{lost_s} s at {at}: {fit:?}");
        assert_eq!(fit.breaks.len(), 1, "{what}");
        assert!((fit.breaks[0].gap_s - lost_s).abs() < 1e-3, "{what}");
        let first_after = pairs.iter().find(|q| q.0 > at).unwrap().0;
        assert!((first_after - fit.breaks[0].audio_s).abs() < 1.01, "{what}");
        fit.place_breaks(&[Break {
            audio_s: at,
            gap_s: lost_s,
        }]);
        assert_eq!(fit.breaks.len(), 1, "{fit:?}");
        assert!((fit.breaks[0].audio_s - at).abs() < 1e-9, "{fit:?}");
        assert!((fit.ppm - 20.0).abs() < 0.1, "{fit:?}");
        let over = fit.map(end_s) - end_s * clock::card_scale(20.0);
        assert!((over - lost_s).abs() < 1e-3, "{over} s, {what}");
    }
}
