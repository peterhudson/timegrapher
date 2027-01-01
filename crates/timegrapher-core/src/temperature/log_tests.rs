//! A take's temperature log: which readings make a row, where a row is, and
//! what a break, too few readings or a torn line leaves out.

use super::super::{of_take, tests::dir, Given};
use super::*;
use crate::capture::Block;
use crate::recorder::{Recorder, SessionInfo};
use crate::session::Position;
use std::fs;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

/// A take recorded at 100 Hz in blocks of half a second, its sensor asked
/// by the test: `now` is the host's time, seconds.
struct Take {
    rec: Recorder,
    sensor: Sensor,
    now: f64,
}

fn host(s: f64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs_f64(1_700_000_000.0 + s)
}

impl Take {
    fn new(name: &str) -> Take {
        let info = SessionInfo {
            watch: String::new(),
            position: "DU".into(),
            lift_deg: 52.0,
            bph: None,
            device: "test".into(),
            sample_rate: 100,
            bits: 16,
            software: "test".into(),
            calibre: String::new(),
            escapement: None,
        };
        let mut rec = Recorder::start(&dir(name), info).unwrap();
        let sensor = Sensor::default();
        rec.log_temperature(Some(sensor.clone()));
        let now = 0.0;
        Take { rec, sensor, now }
    }

    /// `s` seconds of sound, the sensor giving `c` of the take's second
    /// once a second, where it gives one.
    fn hear(&mut self, s: usize, c: impl Fn(usize) -> Option<f64>) {
        for i in 0..2 * s {
            if i % 2 == 0 {
                self.wait(0.0, c(i / 2));
            }
            self.now += 0.5;
            self.block();
        }
    }

    /// `s` seconds with no sound, then a reading.
    fn wait(&mut self, s: f64, c: Option<f64>) {
        self.now += s;
        if let Some(c) = c {
            self.sensor.take(host(self.now + 0.1), c);
        }
    }

    fn block(&mut self) {
        let samples = vec![0.0; 50];
        let at = host(self.now);
        self.rec.write(&Block { samples, at }).unwrap();
    }

    fn rows(&self) -> Vec<(f64, f64)> {
        let read = Log::read(self.rec.dir());
        assert_eq!(&read, self.rec.temperature_log(), "as it is in the file");
        read.rows
    }

    fn end(self) -> PathBuf {
        let dir = self.rec.dir().to_path_buf();
        drop(self.rec);
        dir
    }
}

/// One figure for each 10 s, at their middle: two stray readings in a row
/// of ten set nothing, and the last 10 s, not over, have none.
#[test]
fn a_row_is_the_median_of_10_s_at_its_middle() {
    let mut t = Take::new("log-rows");
    t.hear(25, |i| {
        Some(match i {
            3 | 4 => 85.0,
            0..10 => 22.0 + i as f64 / 10.0,
            _ => 23.04,
        })
    });
    // 22.0 22.1 22.2 22.5 22.6 | 22.7 22.8 22.9 85 85
    assert_eq!(t.rows(), [(5.0, 22.65), (15.0, 23.04)]);
    let dir = t.end();
    let own = of_take(&dir).unwrap();
    assert_eq!(own.source, Source::Logged);
    assert_eq!((own.low_c, own.high_c), (22.7, 23.0), "to a tenth");
    assert_eq!(own.line(), "Temperature: 22.7 to 23.0 °C.");
    let _ = fs::remove_dir_all(dir.parent().unwrap());
}

/// Five readings make a row and four don't; nothing is filled in.
#[test]
fn a_row_needs_five_readings() {
    let mut t = Take::new("log-few");
    t.hear(10, |i| (i < 5).then_some(21.0));
    t.hear(10, |i| (i < 4).then_some(30.0));
    t.hear(10, |_| None);
    t.hear(10, |_| Some(22.0));
    assert_eq!(t.rows(), [(5.0, 21.0), (35.0, 22.0)]);
    let _ = fs::remove_dir_all(t.end().parent().unwrap());
}

/// At a break the 10 s begin anew: what was read before it, and while
/// paused, is in no row after it.
#[test]
fn no_row_is_of_both_sides_of_a_break() {
    let mut t = Take::new("log-break");
    t.hear(16, |_| Some(20.0));
    t.rec.pause().unwrap();
    for _ in 0..60 {
        t.wait(1.0, Some(40.0));
    }
    t.now += 0.5;
    t.hear(10, |_| Some(25.0));
    assert_eq!(t.rows(), [(5.0, 20.0), (21.0, 25.0)]);
    let _ = fs::remove_dir_all(t.end().parent().unwrap());
}

/// Sound written late, all at once, has each reading where it was read.
#[test]
fn sound_written_late_keeps_its_rows() {
    let mut t = Take::new("log-late");
    for s in 0..20 {
        t.sensor.take(host(s as f64 + 0.1), 20.0 + (s / 10) as f64);
    }
    let late = Block {
        samples: vec![0.0; 2000],
        at: host(20.0),
    };
    t.rec.write(&late).unwrap();
    assert_eq!(t.rows(), [(5.0, 20.0), (15.0, 21.0)]);
    let _ = fs::remove_dir_all(t.end().parent().unwrap());
}

/// Sound that waited and is written in its own blocks, after readings made
/// since, has each reading in the 10 s it was read in.
#[test]
fn sound_that_waited_has_no_reading_made_after_it() {
    let mut t = Take::new("log-waited");
    for s in 0..20 {
        t.sensor.take(host(s as f64 + 0.1), 20.0 + (s / 10) as f64);
    }
    for _ in 0..40 {
        t.now += 0.5;
        t.block();
    }
    assert_eq!(t.rows(), [(5.0, 20.0), (15.0, 21.0)]);
    let _ = fs::remove_dir_all(t.end().parent().unwrap());
}

/// With no reading there is no file; turned off, nothing more is logged,
/// and on again only what is read from then on.
#[test]
fn a_take_with_no_reading_has_no_file() {
    let mut t = Take::new("log-none");
    t.hear(12, |_| None);
    assert!(!t.rec.dir().join(FILE).exists());
    t.rec.log_temperature(None);
    t.hear(10, |_| Some(22.0));
    assert!(!t.rec.dir().join(FILE).exists());
    t.rec.log_temperature(Some(t.sensor.clone()));
    t.hear(10, |_| Some(23.0));
    assert_eq!(t.rows(), [(27.0, 23.0)]);
    let _ = fs::remove_dir_all(t.end().parent().unwrap());
}

/// A log that can't be written stops no recording.
#[test]
fn a_log_that_cant_be_written_stops_nothing() {
    let mut t = Take::new("log-refused");
    fs::create_dir(t.rec.dir().join(FILE)).unwrap();
    t.hear(20, |_| Some(22.0));
    assert_eq!(t.rec.duration_s(), 20.0);
    assert!(t.rec.temperature_log().is_empty());
    let _ = fs::remove_dir_all(t.end().parent().unwrap());
}

/// The log is saved with the take's copy, up to its last row then, and
/// grows there with the next save.
#[test]
fn a_saved_copy_has_the_log() {
    let mut t = Take::new("log-copy");
    let to = t.rec.dir().with_file_name("saved");
    t.hear(12, |_| Some(22.0));
    let copy = t.rec.save_copy(&to, "", None).unwrap();
    assert_eq!(Log::read(&copy).rows, [(5.0, 22.0)]);
    t.hear(10, |_| Some(23.0));
    assert_eq!(t.rec.save_copy(&to, "", None).unwrap(), copy);
    assert_eq!(Log::read(&copy).rows.len(), 2);
    let (_, kept) = t.rec.analysis_copy_files("", None, &[]).unwrap();
    assert!(kept.iter().any(|(n, _)| n == FILE), "nor without its sound");
    let _ = fs::remove_dir_all(t.end().parent().unwrap());
}

/// Lines cut short or that aren't rows are passed over, a column added
/// later is too, and a file with other columns has none.
#[test]
fn only_whole_rows_are_read() {
    let rows = |text: &str| Log::parse(text).rows;
    let head = "# note\ntake_s,temperature_c\n";
    assert_eq!(rows(&format!("{head}5.00,22.41\n15.00,2")), [(5.0, 22.41)]);
    let odd = "5.00,2\n15.00,22.41,1\nx,22\n25.00,NaN\n35.00,22.50\n";
    assert_eq!(rows(&format!("{head}{odd}")), [(5.0, 2.0), (35.0, 22.5)]);
    // Saved again by a spreadsheet, it may start with a byte-order mark.
    let marked = format!("\u{feff}{head}5.00,22.41\n");
    assert_eq!(rows(&marked), [(5.0, 22.41)]);
    let two = "take_s,temperature_c,temperature_2_c\n5.00,22.41,30.00\n";
    assert_eq!(rows(two), [(5.0, 22.41)]);
    let swapped = "temperature_2_c,temperature_c,take_s\r\n30.00,22.41,5.00\r\n";
    assert_eq!(rows(swapped), [(5.0, 22.41)]);
    assert!(rows("a,b\n1,2\n").is_empty());
    assert!(rows("").is_empty());
}

/// A folder with a log of a row each 10 s from 5 s on.
fn logged(name: &str, about: &str, toml: &str, c: &[f64]) -> PathBuf {
    let d = dir(name);
    let rows = c.iter().zip(0..);
    let rows = rows.map(|(c, i)| format!("{}.00,{c:.2}\n", 10 * i + 5));
    let text = format!("take_s,temperature_c\n{}", rows.collect::<String>());
    fs::write(d.join(FILE), text).unwrap();
    fs::write(d.join(crate::take::RECORD), about).unwrap();
    if !toml.is_empty() {
        fs::write(d.join(crate::take::MANIFEST), toml).unwrap();
    }
    d
}

fn entry(position: &str, from: u32, to: u32) -> String {
    format!(
        "[[recording]]\nfile = \".\"\nposition = \"{position}\"\nstart_s = {from}\nend_s = {to}\n"
    )
}

/// Each position has the rows of its own measured stretch, a row being the
/// one's its middle is in, and the take the lowest and highest over them
/// all: never a row of the settling between. A typed one is not shown
/// beside them.
#[test]
fn each_position_has_its_own_stretchs() {
    let typed = "{\"typed_temperature_c\": 19.0}";
    let toml = [entry("DU", 0, 15), entry("DD", 25, 45), entry("9H", 46, 49)].concat();
    let d = logged(
        "log-positions",
        typed,
        &toml,
        &[22.0, 30.0, 23.0, 23.5, 24.0],
    );
    let given = Given::of_take(&d);
    let words = |t: Option<Temperature>| t.map(|t| t.words());
    let at = |p| words(given.at(p)).unwrap_or_default();
    assert_eq!(at(Position::H9), "");
    assert_eq!(at(Position::CH), "22.0 °C");
    assert_eq!(at(Position::CB), "23.0 to 23.5 °C");
    let all = "22.0 to 23.5 °C, for 2 of 3 readings";
    assert_eq!(words(given.over).unwrap(), all);
    let m = crate::library::manifest_of(&d).unwrap();
    let own: Vec<_> = m.recordings.iter().map(|e| words(given.of(e))).collect();
    assert_eq!(own[1].as_deref(), Some("23.0 to 23.5 °C"));
    assert_eq!(own[2], None);
    let _ = fs::remove_dir_all(d);
}

/// A log with no row in what is read says nothing, and the typed one is
/// the take's again; an empty log is as none.
#[test]
fn a_typed_one_stands_where_nothing_logged_is_read() {
    let typed = "{\"typed_temperature_c\": 19.0}";
    for (c, to) in [(&[22.0][..], 4), (&[], 60)] {
        let d = logged("log-typed", typed, &entry("DU", 0, to), c);
        assert_eq!(of_take(&d).unwrap().words(), "19.0 °C, typed in");
        let _ = fs::remove_dir_all(d);
    }
}

/// Logged and typed ones of several takes: the logged alone, and of how
/// many.
#[test]
fn a_typed_one_is_never_joined_to_a_logged_one() {
    let d = logged("log-with-typed", "{}", "", &[22.0]);
    let both = [Temperature::typed(30.0), of_take(&d)];
    let words = super::super::over(&both).unwrap().words();
    assert_eq!(words, "22.0 °C, for 1 of 2 readings");
    let _ = fs::remove_dir_all(d);
}

/// With the take's first hours gone, a row is at its place in the sound
/// left.
#[test]
fn rows_are_placed_in_the_sound_left() {
    let about = "{\"sample_rate\": 1, \"segments\": [\"audio-001.wav\", \"audio-002.wav\"]}";
    let d = logged("log-gone", about, "", &vec![22.0; 362]);
    fs::write(d.join("audio-002.wav"), b"").unwrap();
    assert_eq!(Log::read(&d).rows, [(5.0, 22.0), (15.0, 22.0)]);
    let _ = fs::remove_dir_all(d);
}

/// With an hour gone from between two, where a row is can't be known, and
/// none is read.
#[test]
fn an_hour_gone_from_the_middle_leaves_no_rows() {
    let hours = ["audio-001.wav", "audio-002.wav", "audio-003.wav"];
    let about = serde_json::json!({ "sample_rate": 1, "segments": hours }).to_string();
    let d = logged("log-middle", &about, "", &[22.0, 23.0]);
    for f in [hours[0], hours[2]] {
        fs::write(d.join(f), b"").unwrap();
    }
    assert!(Log::read(&d).is_empty());
    let _ = fs::remove_dir_all(d);
}

/// In a run a stand turns, a position's is over the stretches it was
/// measured in alone, never a turn's or a Settle's.
#[test]
fn a_turned_runs_positions_have_their_own() {
    let c = [
        22.0, 22.1, 40.0, 24.0, 24.1, 40.0, 22.2, 22.3, 40.0, 24.2, 24.3,
    ];
    let toml = "[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    let d = logged("log-turned", "{}", toml, &c);
    let visits = [("DU", 0), ("DD", 27), ("DU", 54), ("DD", 81)].map(|(p, from)| {
        serde_json::json!({ "position": p, "from_s": from, "measure_from_s": from + 5,
            "to_s": from + 25 })
    });
    let run = serde_json::json!({
        "schema": "power-reserve/1", "started_utc": "2026-12-20T10:00:00Z",
        "position": "DU DD", "sound_kept": true, "ending": "by_hand",
        "first_beat_s": 0.05, "last_beat_s": 105.9, "run_s": 105.85,
        "cycle": { "positions": ["DU", "DD"], "settle_s": 5.0, "each_s": 20.0,
            "visits": visits, "pause_positions": [], "stopped_in": null },
    });
    fs::write(d.join("power-reserve.json"), run.to_string()).unwrap();
    let given = Given::of_take(&d);
    let at = |p| given.at(p).unwrap().figures();
    assert_eq!(at(Position::CH), "22.0 to 22.3");
    assert_eq!(at(Position::CB), "24.0 to 24.3");
    assert_eq!(given.over.unwrap().figures(), "22.0 to 24.3");
    let _ = fs::remove_dir_all(d);
}

/// A take being recorded has the figures its saved copy will.
#[test]
fn a_take_being_recorded_has_its_copys_figures() {
    let toml = [entry("DU", 0, 15), entry("DD", 25, 45)].concat();
    let d = logged("log-live", "{}", &toml, &[22.0, 30.0, 23.0, 23.5]);
    let saved = Given::of_take(&d);
    let stretches = [
        (Some(0.0), Some(15.0), Some(Position::CH)),
        (Some(25.0), Some(45.0), Some(Position::CB)),
    ];
    let live = Given::recorded(&Log::read(&d), Temperature::typed(19.0), stretches);
    assert_eq!(live.over, saved.over);
    for p in [Position::CH, Position::CB] {
        assert_eq!(live.at(p), saved.at(p));
    }
    let typed = Temperature::typed(19.0);
    let none = Given::recorded(&Log::default(), typed, stretches);
    assert_eq!((none.over, none.at(Position::CB)), (typed, typed));
    let _ = fs::remove_dir_all(d);
}

/// A session file by hand can list a take's hours one by one, each with
/// its own seconds: an hour's rows are its own (Vernon on #4831).
#[test]
fn an_hour_listed_alone_has_its_own_rows() {
    let hours = ["audio-001.wav", "audio-002.wav"];
    let about = serde_json::json!({ "sample_rate": 1, "segments": hours }).to_string();
    let of = |file: &str, p: &str, to: &str| {
        format!("[[recording]]\nfile = \"{file}\"\nposition = \"{p}\"\n{to}")
    };
    let toml = [
        of(hours[0], "DU", ""),
        of(hours[1], "DD", "start_s = 0\nend_s = 15\n"),
        of("audio-009.wav", "9H", ""),
    ];
    let mut c = vec![22.0; 360];
    c.extend([23.0, 24.0]);
    let d = logged("log-hours", &about, &toml.concat(), &c);
    let has = |p: Position| Given::of_take(&d).at(p).map(|t| t.figures());
    let figures = |c: &str| Some(c.to_string());
    for f in hours {
        fs::write(d.join(f), b"").unwrap();
    }
    assert_eq!(has(Position::CH), figures("22.0"));
    assert_eq!(has(Position::CB), figures("23.0"));
    assert_eq!(has(Position::H9), None, "not one of its hours");
    // Listed whole, an hour has none of the ones before it.
    let whole = [of(hours[0], "DU", ""), of(hours[1], "DD", "")].concat();
    fs::write(d.join(crate::take::MANIFEST), whole).unwrap();
    assert_eq!(has(Position::CB), figures("23.0 to 24.0"));
    fs::write(d.join(crate::take::MANIFEST), toml.concat()).unwrap();
    // The first gone, the second still has its own.
    fs::remove_file(d.join(hours[0])).unwrap();
    assert_eq!(has(Position::CB), figures("23.0"));
    let _ = fs::remove_dir_all(d);
}

/// An hour has the plain mean of its own rows, its end out, to a tenth,
/// where they and one more are 90% of it; else, or with no row, none. A
/// part hour is held to its own length, and time paused in it counts.
#[test]
fn an_hour_needs_nine_tenths_of_its_rows() {
    let whole = Log::of_rows((0..720).map(|i| if i < 360 { 22.0 } else { 30.0 }));
    assert_eq!(whole.mean((0.0, 3600.0), 3600.0), Some(22.0));
    assert_eq!(whole.mean((3600.0, 7200.0), 3600.0), Some(30.0));
    let halves = Log::of_rows((0..360).map(|i| if i < 90 { 22.0 } else { 22.4 }));
    assert_eq!(halves.mean((0.0, 3600.0), 3600.0), Some(22.3));
    // 323 rows and one more are 3240 s.
    let rows = |n: usize| Log::of_rows(vec![22.0; n]);
    assert_eq!(rows(323).mean((0.0, 3600.0), 3600.0), Some(22.0));
    assert_eq!(rows(322).mean((0.0, 3600.0), 3600.0), None);
    // 10 minutes, then the same sound with 2 minutes paused in it.
    assert_eq!(rows(53).mean((0.0, 600.0), 600.0), Some(22.0));
    assert_eq!(rows(52).mean((0.0, 600.0), 600.0), None);
    assert_eq!(rows(53).mean((0.0, 600.0), 720.0), None);
    // No row falls in it, however short it is.
    assert_eq!(rows(60).mean((6.0, 14.0), 8.0), None);
}

/// The strip's line goes from row to row, holds a row's figure to the ends
/// of its own 10 s, and breaks where none was logged and over a pause.
#[test]
fn the_line_breaks_where_nothing_was_logged() {
    let log = Log::of_rows([22.0, 23.0, f64::NAN, 25.0]);
    let at = |log: &Log, from, to| -> Vec<Option<f64>> {
        let line = log.line(from, to, 2.5);
        let value = |p: &[f64; 2]| Some(p[1]).filter(|v| v.is_finite());
        line.iter().map(value).collect()
    };
    let (a, b) = (Some(22.0), Some(23.0));
    let rise = [Some(22.25), Some(22.5), Some(22.75)];
    assert_eq!(at(&log, 0.0, 5.0), [a, a, a]);
    assert_eq!(at(&log, 7.5, 12.5), rise);
    assert_eq!(at(&log, 15.0, 20.0), [b, b, b]);
    assert_eq!(at(&log, 22.5, 27.5), [None; 3]);
    assert_eq!(at(&log, 30.0, 45.0)[..5], [Some(25.0); 5]);
    assert_eq!(at(&log, 42.5, 45.0), [None; 2]);
    // Steps wider than a row are made smaller, so the gap still shows.
    let gap = |l: Vec<[f64; 2]>| l.iter().any(|p| p[1].is_nan());
    assert!(gap(log.line(0.0, 40.0, 720.0)));
    // The second row 3 s later, as after a pause begun part way in a row.
    let paused = log.on_clock(|s| if s > 10.0 { s + 3.0 } else { s });
    assert_eq!(at(&paused, 10.0, 15.0), [a, None, b]);
}

/// The log of an entry is in the seconds of the sound it names: one of a
/// take's hours from that hour's start, several from the first's.
#[test]
fn an_entrys_log_is_in_its_own_sound() {
    let hours = ["audio-001.wav", "audio-002.wav", "audio-003.wav"];
    let about = serde_json::json!({ "sample_rate": 1, "segments": hours }).to_string();
    let c: Vec<f64> = (0..1080).map(|i| 20.0 + f64::from(i / 360)).collect();
    let d = logged("log-entry", &about, "", &c);
    for f in hours {
        fs::write(d.join(f), b"").unwrap();
    }
    let of = |file: &str| {
        let file = file.to_string();
        let e = RecordingEntry {
            file,
            ..Default::default()
        };
        Log::of_entry(&d, &e).rows
    };
    let whole = of(".");
    assert_eq!((whole.len(), whole[0]), (1080, (5.0, 20.0)));
    let second = of(hours[1]);
    assert_eq!((second.len(), second[0]), (360, (5.0, 21.0)));
    assert_eq!(second[359], (3595.0, 21.0));
    let _ = fs::remove_dir_all(d);
}
