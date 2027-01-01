//! The temperature in a run's hours: which rows each has, over a pause, a
//! part hour and masked sound, and its chart, column and file.

use super::*;
use crate::breaks::Break;
use crate::power_reserve::{hours_of_run, Results};
use crate::scenarios::{beat_log, Scenario};
use crate::stream::BeatLog;
use crate::temperature::log::Log;

/// A steady watch heard for `s` seconds.
fn heard(s: f64) -> BeatLog {
    let run = Scenario {
        name: "steady run",
        summary: "",
        expect: "",
        finds: &[],
        duration_s: s,
        rate: Box::new(|_| 5.0),
        amplitude: Box::new(|_| 280.0),
        beat_error: Box::new(|_| 0.4),
    };
    beat_log(&run, 7)
}

fn sound<'a>(log: &'a BeatLog, temperature: &'a Log) -> Sound<'a> {
    Sound {
        log,
        clock: None,
        breaks: &[],
        masked: &[],
        lost: &[],
        temperature,
    }
}

fn temperatures(sound: &Sound, run: (f64, f64)) -> Vec<Option<f64>> {
    let hours = hours_of_run(sound, run, 0, &[], None);
    hours.iter().map(|h| h.temperature_c).collect()
}

/// Each hour from the first beat has its own rows, the last part hour held
/// to its own length. Sound masked by hand takes nothing away, and no other
/// figure is moved.
#[test]
fn each_hour_has_what_was_logged_in_it() {
    let log = heard(9000.0);
    // 22 °C to 3600 s, then 24 °C, the first beat counted at 600 s.
    let c = Log::of_rows((0..900).map(|i| if i < 360 { 22.0 } else { 24.0 }));
    let with = sound(&log, &c);
    let run = (600.0, 9000.0);
    assert_eq!(
        temperatures(&with, run),
        [Some(22.3), Some(24.0), Some(24.0)]
    );
    let masked = Sound {
        masked: &[(600.0, 4000.0)],
        ..with
    };
    assert_eq!(temperatures(&masked, run)[0], Some(22.3));
    let mut hours = hours_of_run(&with, run, 0, &[], None);
    for h in &mut hours {
        h.temperature_c = None;
    }
    let without = hours_of_run(&sound(&log, Log::NONE_LOGGED), run, 0, &[], None);
    assert_eq!(hours, without);
}

/// A pause is time not logged: an hour with 5 minutes of it still has its
/// figure, one with 10 has none, and the hour after has its own rows.
#[test]
fn time_paused_was_not_logged() {
    let log = heard(7200.0);
    let c = Log::of_rows((0..720).map(|i| if i < 360 { 22.0 } else { 24.0 }));
    for (gap_s, first) in [(300.0, Some(22.0)), (600.0, None)] {
        let breaks = [Break {
            audio_s: 1800.0,
            gap_s,
        }];
        let paused = Sound {
            breaks: &breaks,
            ..sound(&log, &c)
        };
        let t = temperatures(&paused, (0.0, 7200.0));
        assert_eq!(t[0], first, "{gap_s}");
        // It begins as much sooner in the sound: 30 or 60 rows at 22 °C.
        let second = 24.0 - 2.0 * gap_s / 3600.0;
        let second = (10.0 * second).round() / 10.0;
        assert_eq!(t[1], Some(second), "{gap_s}");
    }
}

/// An hour as in a file, `c` its temperature.
fn hour(hour: u32, c: Option<f64>) -> Hour {
    Hour {
        temperature_c: c,
        ..serde_json::from_value(serde_json::json!({
            "hour": hour, "span_s": 3600.0, "read_s": 3600.0
        }))
        .unwrap()
    }
}

/// Its scale has round ends at least 2 °C apart, and none with no figure.
#[test]
fn the_scale_spans_two_degrees() {
    let of = |c: &[f64]| {
        let hours: Vec<Hour> = c.iter().map(|&c| hour(0, Some(c))).collect();
        axis(&hours)
    };
    let [lo, hi, step] = of(&[22.5, 22.6]).unwrap();
    assert!(hi - lo >= 2.0 && lo <= 21.6 && hi >= 23.5, "{lo} to {hi}");
    assert_eq!(step, 0.5);
    let [lo, hi, _] = of(&[18.0, 26.0]).unwrap();
    assert!(lo <= 18.0 && hi >= 26.0 && hi - lo <= 12.0, "{lo} to {hi}");
    assert_eq!(of(&[]), None);
    assert_eq!(axis(&[hour(0, None)]), None);
}

/// The results file, the JSON of every surface, has an hour's temperature
/// where there is one alone, and a file from before reads with none. The
/// CSV has a column of it where any hour has one.
#[test]
fn the_file_and_the_csv_have_it_where_there_is_one() {
    let results = |hours: Vec<Hour>| -> Results {
        let text = serde_json::json!({
            "schema": crate::power_reserve::SCHEMA, "started_utc": "", "position": "DU", "first_beat_s": 0.0, "last_beat_s": 7200.0,
            "run_s": 7200.0, "ending": "stopped", "pauses": [], "sound_kept": true,
            "hours": hours,
        });
        serde_json::from_value(text).unwrap()
    };
    let with = results(vec![hour(0, Some(22.5)), hour(1, None)]);
    let json = serde_json::to_value(&with).unwrap();
    assert_eq!(json["hours"][0]["temperature_c"], 22.5);
    assert!(json["hours"][1].get("temperature_c").is_none());
    let csv = |r: &Results| crate::csv_report::power_reserve(r, "", ',');
    let text = csv(&with);
    let ends: Vec<&str> = (text.lines().skip_while(|l| !l.starts_with("Hour,")))
        .map(|l| l.rsplit(',').next().unwrap())
        .collect();
    assert_eq!(ends, ["Temperature (°C)", "22.5", ""]);
    let without = csv(&results(vec![hour(0, None)]));
    assert!(!without.contains("Temperature"), "{without}");
}
