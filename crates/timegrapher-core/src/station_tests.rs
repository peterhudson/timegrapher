//! Two stations recording side by side, headless (#1862 acceptance 2):
//! each keeps its own clock, sound, gaps and folder whatever the other
//! does.

use super::*;
use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn input(label: &str, rate: u32, is_file: bool) -> Input {
    Input {
        label: label.into(),
        device_id: (!is_file).then(|| format!("id-{label}")),
        twin: false,
        sample_rate: rate,
        bits: 16,
        is_file,
    }
}

fn info(watch: &str, position: &str) -> SessionInfo {
    SessionInfo {
        watch: watch.into(),
        position: position.into(),
        lift_deg: 52.0,
        bph: None,
        // The station's own input fills these in.
        device: "not this".into(),
        sample_rate: 1,
        bits: 8,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    }
}

fn parent(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("otg-station-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

/// A station's sound: its own steady level, told apart from the other's.
struct Feed {
    rate: u32,
    level: f32,
    /// Frames sent so far.
    sent: u64,
    t0: SystemTime,
}

impl Feed {
    fn new(rate: u32, level: f32) -> Feed {
        Feed {
            rate,
            level,
            sent: 0,
            t0: UNIX_EPOCH + Duration::from_secs(1_800_000_000),
        }
    }

    /// The next tenth of a second, arriving `late_s` after its time.
    fn next(&mut self, late_s: f64) -> Event {
        let n = (self.rate / 10) as usize;
        self.sent += n as u64;
        let at = self.t0 + Duration::from_secs_f64(self.sent as f64 / self.rate as f64 + late_s);
        Event::Audio(Block {
            samples: vec![self.level; n],
            at,
        })
    }
}

fn session(dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(dir.join(crate::take::RECORD)).unwrap()).unwrap()
}

/// Every sample of the take kept at `dir`, in order.
fn sound(dir: &Path) -> Vec<f32> {
    let listed: Vec<String> = session(dir)["segments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect();
    crate::recording_order::recordings_in(dir, &listed)
        .unwrap()
        .iter()
        .flat_map(|f| crate::audio::load(f).unwrap().samples)
        .collect()
}

/// The clock log's frame counts, in order.
fn clock_frames(dir: &Path) -> Vec<u64> {
    fs::read_to_string(dir.join(crate::take::CLOCK_LOG))
        .unwrap()
        .lines()
        .filter_map(|l| l.split(',').nth(1)?.parse().ok())
        .collect()
}

fn all_near(x: &[f32], level: f32) -> bool {
    x.iter().all(|s| (s - level).abs() < 1e-3)
}

/// One event taken in and everything it lets through kept, as a caller
/// that stops for nothing keeps it.
fn take(st: &mut Station, event: Event) -> Result<(Vec<Heard>, bool), String> {
    let arrived = st.arrive(event)?;
    let mut heard = Vec::new();
    for live in arrived.lives {
        heard.extend(st.keep(live)?);
    }
    Ok((heard, arrived.ended))
}

/// Feed `n` tenths of a second to the station.
fn feed(st: &mut Station, f: &mut Feed, n: usize) {
    for _ in 0..n {
        take(st, f.next(0.0)).unwrap();
    }
}

/// Two file-backed stations at different rates, their blocks taken in
/// either order, each write a take of their own: their own sound, rate,
/// input and clock log, in folders of their own.
#[test]
fn two_stations_at_different_rates_write_independent_takes_in_either_order() {
    for a_first in [true, false] {
        let parent = parent(&format!("order-{a_first}"));
        let mut a = Station::new(input("mic A", 8000, true));
        let mut b = Station::new(input("mic B", 12000, true));
        a.start(&parent, info("Alpha", "DU"), None).unwrap();
        b.start(&parent, info("Beta", "CL"), None).unwrap();
        let (mut fa, mut fb) = (Feed::new(8000, 0.25), Feed::new(12000, -0.5));
        // 25 s of each, a clock line every 10 s of sound.
        for _ in 0..250 {
            let (ea, eb) = (fa.next(0.0), fb.next(0.0));
            if a_first {
                take(&mut a, ea).unwrap();
                take(&mut b, eb).unwrap();
            } else {
                take(&mut b, eb).unwrap();
                take(&mut a, ea).unwrap();
            }
        }
        let (da, db) = (a.stop().unwrap(), b.stop().unwrap());
        assert_ne!(da, db);
        for (dir, rate, level, label, watch) in [
            (&da, 8000u64, 0.25, "mic A", "Alpha"),
            (&db, 12000, -0.5, "mic B", "Beta"),
        ] {
            let s = session(dir);
            assert_eq!(s["sample_rate"], rate, "{a_first}");
            assert_eq!(s["device"], label);
            assert_eq!(s["watch"], watch);
            assert_eq!(s["bits"], 16);
            assert_eq!(s["duration_s"], 25.0);
            let x = sound(dir);
            assert_eq!(x.len() as u64, 25 * rate, "{a_first}");
            assert!(all_near(&x, level), "{label}: only its own sound");
            assert_eq!(clock_frames(dir).last(), Some(&(25 * rate)));
        }
    }
}

/// One station loses sound and is stopped while the other carries on: the
/// other keeps its clock, its sound, its folder and no break, and the gap
/// on the first is the first's alone.
#[test]
fn stopping_one_station_leaves_the_other_as_it_was() {
    let parent = parent("one-of-two");
    let mut a = Station::new(input("mic A", 8000, false));
    let mut b = Station::new(input("mic B", 16000, false));
    let a_dir = a
        .start(&parent, info("Alpha", "DU"), None)
        .unwrap()
        .to_path_buf();
    let b_dir = b
        .start(&parent, info("Beta", "DU"), None)
        .unwrap()
        .to_path_buf();
    let (mut fa, mut fb) = (Feed::new(8000, 0.25), Feed::new(16000, -0.5));
    feed(&mut a, &mut fa, 120);
    feed(&mut b, &mut fb, 120);
    // A's input drops a second of sound: a break in A's take.
    let (lost, _) = take(&mut a, Event::Lost(8000)).unwrap();
    assert!(matches!(lost[..], [Heard::Break(Live::Dropped(_))]));
    fa.sent += 8000;
    feed(&mut a, &mut fa, 30);
    feed(&mut b, &mut fb, 30);
    feed(&mut b, &mut fb, 100);
    feed(&mut a, &mut fa, 50);
    feed(&mut b, &mut fb, 50);
    let a_kept = a.stop().unwrap();
    assert_eq!(a_kept, a_dir);
    // B carries on after A has stopped.
    feed(&mut b, &mut fb, 100);
    let b_kept = b.stop().unwrap();
    assert_eq!(b_kept, b_dir);

    let sa = session(&a_kept);
    assert_eq!(sa["position"], "DU");
    assert_eq!(sa["device"], "mic A");
    assert_eq!(sa["device_id"], "id-mic A");
    assert_eq!(sa["breaks"].as_array().map(Vec::len), Some(1), "{sa}");
    assert_eq!(sa["duration_s"], 20.0);
    assert!(all_near(&sound(&a_kept), 0.25));

    let sb = session(&b_kept);
    assert_eq!(sb["position"], "DU");
    assert_eq!(sb["device_id"], "id-mic B");
    assert!(sb.get("breaks").is_none(), "B never broke: {sb}");
    assert_eq!(sb["duration_s"], 40.0);
    let xb = sound(&b_kept);
    assert_eq!(xb.len(), 40 * 16000);
    assert!(all_near(&xb, -0.5));
    // B's clock log as for a take on its own: a line at its first
    // block, each second over the first 3 s, every 10 s from then on
    // (`clock_line_due`), and one at its end.
    let tenth = 1600;
    assert_eq!(
        clock_frames(&b_kept),
        vec![
            tenth,
            tenth + 16_000,
            tenth + 32_000,
            193_600,
            353_600,
            513_600,
            640_000
        ]
    );
}

/// A take cut off as a kill cuts it, its station started again: a new
/// take in a folder of its own, the cut one still reading its sound,
/// and the other station untouched.
#[test]
fn a_station_starts_again_after_its_take_was_cut_off() {
    let parent = parent("restart");
    let mut a = Station::new(input("mic A", 8000, false));
    let mut b = Station::new(input("mic B", 8000, false));
    a.start(&parent, info("Alpha", "DU"), None).unwrap();
    let b_dir = b
        .start(&parent, info("Beta", "DU"), None)
        .unwrap()
        .to_path_buf();
    let (mut fa, mut fb) = (Feed::new(8000, 0.25), Feed::new(8000, -0.5));
    feed(&mut a, &mut fa, 150);
    feed(&mut b, &mut fb, 150);
    let cut = a.take.take().unwrap().killed();
    assert!(!crate::recorder::in_use(&cut));
    // The station is free again, and starts a new take beside the cut one.
    let mut fa = Feed::new(8000, 0.75);
    let again = a
        .start(&parent, info("Alpha", "DU"), None)
        .unwrap()
        .to_path_buf();
    assert_ne!(again, cut);
    feed(&mut a, &mut fa, 50);
    feed(&mut b, &mut fb, 50);
    let again = a.stop().unwrap();
    let b_kept = b.stop().unwrap();
    assert_eq!(b_kept, b_dir);
    // The cut take reads the sound that reached the disk once mended: at
    // least up to its last clock line, 12.1 s, which flushed it.
    let held = crate::recorder::mend_stopped(&cut).unwrap().unwrap();
    assert!((12.1..=15.0).contains(&held), "{held}");
    assert_eq!(session(&cut)["duration_s"], held);
    let x = sound(&cut);
    assert_eq!(x.len() as f64, held * 8000.0);
    assert!(all_near(&x, 0.25));
    assert_eq!(session(&again)["duration_s"], 5.0);
    assert!(all_near(&sound(&again), 0.75));
    assert_eq!(session(&b_kept)["duration_s"], 20.0);
    assert!(all_near(&sound(&b_kept), -0.5));
}

/// A take started for some seconds keeps exactly that much sound, and
/// nothing after it, a break included.
#[test]
fn a_take_keeps_the_seconds_it_was_started_for() {
    let parent = parent("limit");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), Some(2.55)).unwrap();
    let mut f = Feed::new(8000, 0.25);
    let mut kept = 0;
    while !st.full() {
        for h in take(&mut st, f.next(0.0)).unwrap().0 {
            if let Heard::Sound(b) = h {
                kept += b.samples.len();
            }
        }
    }
    assert_eq!(kept, 20_400);
    assert_eq!(st.recorded_s(), 2.55);
    assert!(take(&mut st, Event::Lost(800)).unwrap().0.is_empty());
    assert!(take(&mut st, f.next(0.0)).unwrap().0.is_empty());
    let dir = st.stop().unwrap();
    assert!(session(&dir).get("breaks").is_none());
    assert_eq!(sound(&dir).len(), 20_400);
}

/// A live input's sound goes through the gap rule: a jump in its arrival
/// is a break. A file's never does, whatever its blocks' times.
#[test]
fn only_a_live_inputs_sound_goes_through_the_gap_rule() {
    for is_file in [false, true] {
        let parent = parent(&format!("gap-{is_file}"));
        let mut st = Station::new(input("in", 8000, is_file));
        st.start(&parent, info("W", "DU"), None).unwrap();
        let mut f = Feed::new(8000, 0.25);
        let mut breaks = 0;
        for k in 0..100 {
            // Five seconds with no sound after the first three.
            let late = if k >= 30 { 5.0 } else { 0.0 };
            let (heard, _) = take(&mut st, f.next(late)).unwrap();
            breaks += heard
                .iter()
                .filter(|h| matches!(h, Heard::Break(_)))
                .count();
        }
        let (end, ended) = take(&mut st, Event::End).unwrap();
        assert!(ended);
        breaks += end.iter().filter(|h| matches!(h, Heard::Break(_))).count();
        let dir = st.stop().unwrap();
        let listed = session(&dir)
            .get("breaks")
            .and_then(|b| b.as_array().map(Vec::len))
            .unwrap_or(0);
        assert_eq!((breaks, listed), if is_file { (0, 0) } else { (1, 1) });
        assert_eq!(sound(&dir).len(), 80_000, "no sound is lost or made up");
    }
}

/// A second take while one is being recorded is refused, and an input's
/// error is given back as it says it.
#[test]
fn a_station_records_one_take_at_a_time() {
    let parent = parent("one");
    let mut st = Station::new(input("mic", 8000, false));
    assert!(take(&mut st, Event::Glitch).is_err(), "no take yet");
    st.start(&parent, info("W", "DU"), None).unwrap();
    let e = st.start(&parent, info("W", "DU"), None).unwrap_err();
    assert!(e.contains("still being recorded"), "{e}");
    assert_eq!(
        take(&mut st, Event::Error("unplugged".into())).unwrap_err(),
        "unplugged"
    );
    st.stop().unwrap();
    assert!(st.stop().is_err());
}

/// What arrives is kept only once the caller keeps it: a caller that
/// stops part way (a Power Reserve Test whose watch stopped) leaves the
/// rest out of the take.
#[test]
fn nothing_arrived_is_in_the_take_until_it_is_kept() {
    let parent = parent("kept");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    let mut f = Feed::new(8000, 0.25);
    feed(&mut st, &mut f, 10);
    let arrived = st.arrive(f.next(0.0)).unwrap();
    assert_eq!(arrived.lives.len(), 1);
    assert_eq!(st.recorded_s(), 1.0);
    let dir = st.stop().unwrap();
    assert_eq!(session(&dir)["duration_s"], 1.0);
    assert_eq!(sound(&dir).len(), 8000);
}

/// A station started again starts its take afresh: nothing counted and
/// nothing the gap rule held from the take before (Vernon 231 on #3033).
#[test]
fn a_new_take_on_a_station_starts_from_nothing() {
    let parent = parent("afresh");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), Some(2.0)).unwrap();
    let mut f = Feed::new(8000, 0.25);
    feed(&mut st, &mut f, 20);
    assert!(st.full());
    // A block 5 s late: the gap rule holds it, and the take ends first.
    take(&mut st, f.next(5.0)).unwrap();
    st.stop().unwrap();

    st.start(&parent, info("W", "DU"), Some(1.0)).unwrap();
    assert!(!st.full());
    assert_eq!(st.recorded_s(), 0.0);
    let mut g = Feed::new(8000, -0.5);
    g.t0 += Duration::from_secs(100);
    while !st.full() {
        take(&mut st, g.next(0.0)).unwrap();
    }
    let dir = st.stop().unwrap();
    let x = sound(&dir);
    assert_eq!(x.len(), 8000);
    assert!(all_near(&x, -0.5), "only the new take's sound");
}

/// At the input's end, what the gap rule still holds is kept (Vernon 231
/// on #3033).
#[test]
fn the_end_of_the_input_lets_through_what_was_held() {
    let parent = parent("end-held");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    let mut f = Feed::new(8000, 0.25);
    feed(&mut st, &mut f, 30);
    take(&mut st, f.next(5.0)).unwrap();
    let (_, ended) = take(&mut st, Event::End).unwrap();
    assert!(ended);
    let dir = st.stop().unwrap();
    assert_eq!(sound(&dir).len(), 31 * 800);
}

/// What the input dropped and a glitch it tells of are each a break given
/// back to the caller and saved in the take (Vernon 411 on #3443).
#[test]
fn dropped_sound_and_a_glitch_are_breaks_in_the_take() {
    let parent = parent("lost-glitch");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    let mut f = Feed::new(8000, 0.25);
    let mut events: Vec<Event> = (0..30).map(|_| f.next(0.0)).collect();
    events.push(Event::Lost(4000));
    f.sent += 4000;
    events.extend((0..30).map(|_| f.next(0.0)));
    events.push(Event::Glitch);
    events.extend((0..30).map(|_| f.next(0.0)));
    let heard: Vec<Heard> = events
        .into_iter()
        .flat_map(|e| take(&mut st, e).unwrap().0)
        .collect();
    let breaks = heard.iter().filter(|h| matches!(h, Heard::Break(_)));
    assert_eq!(breaks.count(), 2);
    let dir = st.stop().unwrap();
    assert_eq!(session(&dir)["breaks"].as_array().map(Vec::len), Some(2));
}
