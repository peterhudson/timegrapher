//! Two stations recording side by side, headless (#1862 acceptance 2):
//! each keeps its own clock, sound, gaps and folder whatever the other
//! does.

use super::*;
use std::fs;
use std::sync::mpsc::Receiver;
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

/// One station paused, relabelled and stopped while the other carries
/// on: the other keeps its clock, its sound, its folder and no break,
/// and a gap on the first is the first's alone.
#[test]
fn pausing_relabelling_and_stopping_one_station_leaves_the_other_as_it_was() {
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
    // A pauses and is moved to crown left; B listens on.
    a.pause().unwrap();
    a.relabel(info("Alpha", "CL")).unwrap();
    feed(&mut b, &mut fb, 100);
    fa.t0 += Duration::from_secs(10);
    a.resume();
    feed(&mut a, &mut fa, 50);
    feed(&mut b, &mut fb, 50);
    let a_kept = a.stop().unwrap();
    assert_eq!(a_kept, a_dir);
    // B carries on after A has stopped.
    feed(&mut b, &mut fb, 100);
    assert_eq!(b.dir(), Some(b_dir.as_path()));
    let b_kept = b.stop().unwrap();

    let sa = session(&a_kept);
    assert_eq!(sa["position"], "CL", "A's relabel");
    assert_eq!(sa["first_position"], "DU");
    assert_eq!(sa["device"], "mic A", "a relabel keeps the input");
    assert_eq!(sa["device_id"], "id-mic A");
    assert_eq!(sa["breaks"].as_array().map(Vec::len), Some(2), "{sa}");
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
    // (`clock_line_due`), and one at its end; none where A paused.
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
    assert!(st.dir().is_none());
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

/// A turn as [`Budget::default`] takes, but with a time limit no test
/// reaches, so a loaded machine never cuts a turn a test counts
/// (Vernon 233 on #3035). The time limit is tested on its own.
fn turn() -> Budget {
    Budget {
        events: TURN_EVENTS,
        time: Duration::from_secs(60),
    }
}

/// A queue of `n` tenths of a second from `f`, as a live input's queue
/// holds them, and its sending side, which a test drops to end it.
fn queued(f: &mut Feed, n: usize) -> (Receiver<Event>, std::sync::mpsc::SyncSender<Event>) {
    let (tx, rx) = std::sync::mpsc::sync_channel(n.max(1) + 4);
    for _ in 0..n {
        tx.send(f.next(0.0)).unwrap();
    }
    (rx, tx)
}

/// A feed whose sound began `ago_s` before now, as an input's sound that
/// waited in its queue arrives.
fn feed_from(rate: u32, level: f32, ago_s: f64) -> Feed {
    let mut f = Feed::new(rate, level);
    f.t0 = SystemTime::now() - Duration::from_secs_f64(ago_s);
    f
}

/// A turn takes everything queued, keeps it in the take, and says how far
/// behind the station is: how long its last block waited to be taken.
#[test]
fn a_turn_keeps_what_is_queued_and_says_how_far_behind_it_is() {
    let parent = parent("drain-all");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    // Ten blocks that arrived 30 s to 29 s ago.
    let mut f = feed_from(8000, 0.25, 30.0);
    let (rx, _tx) = queued(&mut f, 10);
    let d = st.drain(&rx, turn()).unwrap();
    assert!(!d.cut && !d.ended && !d.gone);
    let kept: usize = d
        .heard
        .iter()
        .map(|h| match h {
            Heard::Sound(b) => b.samples.len(),
            Heard::Break(_) => 0,
        })
        .sum();
    assert_eq!(kept, 8000);
    assert_eq!(st.recorded_s(), 1.0);
    let load = st.load();
    // The last block arrived 29 s ago, the first 29.9 s ago.
    assert!((29.0..29.5).contains(&load.behind_s), "{load:?}");
    assert!((29.9..30.4).contains(&load.most_behind_s), "{load:?}");
    assert_eq!(
        (load.dropped_frames, load.glitches, load.turns_cut),
        (0, 0, 0)
    );
    // Nothing queued: a turn takes nothing and isn't cut.
    let d = st.drain(&rx, turn()).unwrap();
    assert!(d.heard.is_empty() && !d.cut);
    assert_eq!(sound(&st.stop().unwrap()).len(), 8000);
}

/// A turn takes no more than its budget, says it was cut, and the next
/// turn takes up where it stopped. A budget always takes one event.
#[test]
fn a_turn_stops_at_its_budget_and_the_next_carries_on() {
    let parent = parent("drain-budget");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    let mut f = feed_from(8000, 0.25, 10.0);
    let (rx, _tx) = queued(&mut f, 10);
    let three = Budget {
        events: 3,
        time: Duration::from_secs(60),
    };
    let d = st.drain(&rx, three).unwrap();
    assert!(d.cut);
    assert_eq!(d.heard.len(), 3);
    assert_eq!(st.load().turns_cut, 1);
    // The default turn is the one the tests take, but for its time.
    let d = Budget::default();
    assert_eq!((d.events, d.time.as_secs_f64()), (TURN_EVENTS, TURN_S));
    // No time at all, or no events, still takes one.
    for none in [
        Budget {
            events: 100,
            time: Duration::ZERO,
        },
        Budget {
            events: 0,
            time: Duration::from_secs(60),
        },
    ] {
        let d = st.drain(&rx, none).unwrap();
        assert!(d.cut);
        assert_eq!(d.heard.len(), 1);
    }
    let d = st.drain(&rx, turn()).unwrap();
    assert!(!d.cut);
    assert_eq!(d.heard.len(), 5);
    assert_eq!(st.load().turns_cut, 3);
    assert_eq!(sound(&st.stop().unwrap()).len(), 8000);
}

/// One station far behind takes no more than its turn, and the station
/// beside it is taken from in the same round: each keeps only its own
/// sound.
#[test]
fn a_station_behind_never_holds_up_the_others() {
    let parent = parent("drain-each");
    let mut a = Station::new(input("mic A", 8000, false));
    let mut b = Station::new(input("mic B", 8000, false));
    a.start(&parent, info("Alpha", "DU"), None).unwrap();
    b.start(&parent, info("Beta", "DU"), None).unwrap();
    let (rx_a, _ta) = queued(&mut feed_from(8000, 0.25, 30.0), 200);
    let (rx_b, _tb) = queued(&mut feed_from(8000, -0.5, 1.0), 5);
    // One round: a turn at A, then one at B.
    let da = a.drain(&rx_a, turn()).unwrap();
    let db = b.drain(&rx_b, turn()).unwrap();
    assert!(da.cut && !db.cut);
    assert_eq!((da.heard.len(), db.heard.len()), (TURN_EVENTS, 5));
    // A catches up over the next rounds.
    for _ in 0..4 {
        a.drain(&rx_a, turn()).unwrap();
        b.drain(&rx_b, turn()).unwrap();
    }
    assert_eq!((a.recorded_s(), b.recorded_s()), (20.0, 0.5));
    // Cut in the first four rounds: the fourth took its last 50 and
    // stopped at its budget without looking for more.
    assert_eq!(a.load().turns_cut, 4, "{:?}", a.load());
    assert_eq!(b.load().turns_cut, 0);
    let (xa, xb) = (sound(&a.stop().unwrap()), sound(&b.stop().unwrap()));
    assert!(all_near(&xa, 0.25) && all_near(&xb, -0.5));
}

/// What the input dropped and its glitches are counted, and each is a
/// break in the take.
#[test]
fn a_turn_counts_dropped_sound_and_glitches() {
    let parent = parent("drain-lost");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    let mut f = feed_from(8000, 0.25, 60.0);
    let (tx, rx) = std::sync::mpsc::sync_channel(128);
    for _ in 0..30 {
        tx.send(f.next(0.0)).unwrap();
    }
    tx.send(Event::Lost(4000)).unwrap();
    f.sent += 4000;
    for _ in 0..30 {
        tx.send(f.next(0.0)).unwrap();
    }
    tx.send(Event::Glitch).unwrap();
    for _ in 0..30 {
        tx.send(f.next(0.0)).unwrap();
    }
    let breaks: usize = (0..4)
        .flat_map(|_| st.drain(&rx, turn()).unwrap().heard)
        .filter(|h| matches!(h, Heard::Break(_)))
        .count();
    let load = st.load();
    assert_eq!((load.dropped_frames, load.glitches), (4000, 1));
    assert_eq!(breaks, 2);
    let dir = st.stop().unwrap();
    assert_eq!(session(&dir)["breaks"].as_array().map(Vec::len), Some(2));
}

/// An input that ends lets through what the gap rule held; an input whose
/// sending side went with no end says it is gone; a full take stops the
/// turn.
#[test]
fn a_turn_stops_at_the_end_of_the_input_or_the_take() {
    let parent = parent("drain-end");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    let mut f = feed_from(8000, 0.25, 20.0);
    let (rx, tx) = queued(&mut f, 5);
    tx.send(Event::End).unwrap();
    tx.send(f.next(0.0)).unwrap();
    let d = st.drain(&rx, turn()).unwrap();
    assert!(d.ended && !d.gone && !d.cut);
    assert_eq!(st.recorded_s(), 0.5, "nothing after the end");
    // The block after the end is left queued; the input then goes.
    drop(tx);
    let d = st.drain(&rx, turn()).unwrap();
    assert!(d.gone && !d.ended);
    st.stop().unwrap();

    st.start(&parent, info("W", "DU"), Some(0.3)).unwrap();
    assert_eq!(st.load(), Load::default(), "a new take counts afresh");
    let (rx, _tx) = queued(&mut f, 10);
    let d = st.drain(&rx, turn()).unwrap();
    assert!(!d.cut && st.full());
    assert_eq!(d.heard.len(), 3);
    assert_eq!(rx.try_iter().count(), 7, "left queued once full");
    st.stop().unwrap();
}

/// A block stamped after now (the wall clock set back since it arrived)
/// reads as not behind, never as a negative backlog.
#[test]
fn a_clock_set_back_reads_as_not_behind() {
    let mut load = Load::default();
    let now = SystemTime::now();
    load.taken(now + Duration::from_secs(5), now);
    assert_eq!(load.behind_s, 0.0);
    load.taken(now - Duration::from_secs(2), now);
    assert_eq!((load.behind_s, load.most_behind_s), (2.0, 2.0));
    load.taken(now, now);
    assert_eq!((load.behind_s, load.most_behind_s), (0.0, 2.0));
}

/// An input gone under a station (no end sent) leaves nothing the gap
/// rule held out of the take.
#[test]
fn an_input_gone_keeps_what_the_gap_rule_held() {
    let parent = parent("drain-gone");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    let mut f = feed_from(8000, 0.25, 60.0);
    let (rx, tx) = queued(&mut f, 30);
    // A block 5 s late: the gap rule holds it until it knows the gap.
    tx.send(f.next(5.0)).unwrap();
    let d = st.drain(&rx, turn()).unwrap();
    assert!(!d.gone);
    assert_eq!(st.recorded_s(), 3.0);
    drop(tx);
    let d = st.drain(&rx, turn()).unwrap();
    assert!(d.gone && !d.ended && !d.cut);
    assert_eq!(st.recorded_s(), 3.1);
    assert_eq!(sound(&st.stop().unwrap()).len(), 31 * 800);
}

/// A live input that fails in the middle of a turn: the turn gives back
/// what it kept, what the gap rule held is kept too, and the error comes
/// with them (Vernon 233 on #3035). A file's error is given back alone.
#[test]
fn a_live_input_that_fails_keeps_what_it_heard() {
    let parent = parent("drain-failed");
    let mut st = Station::new(input("mic", 8000, false));
    st.start(&parent, info("W", "DU"), None).unwrap();
    let mut f = feed_from(8000, 0.25, 60.0);
    let (rx, tx) = queued(&mut f, 30);
    // A block 5 s late: the gap rule holds it until it knows the gap.
    tx.send(f.next(5.0)).unwrap();
    tx.send(Event::Error("input disconnected".into())).unwrap();
    tx.send(f.next(5.0)).unwrap();
    let d = st.drain(&rx, turn()).unwrap();
    assert_eq!(d.failed.as_deref(), Some("input disconnected"));
    assert!(!d.ended && !d.gone && !d.cut);
    let sounds = d
        .heard
        .iter()
        .filter(|h| matches!(h, Heard::Sound(_)))
        .count();
    assert_eq!(sounds, 31);
    assert_eq!(st.recorded_s(), 3.1);
    assert_eq!(rx.try_iter().count(), 1, "nothing taken after the error");
    assert_eq!(sound(&st.stop().unwrap()).len(), 31 * 800);

    let mut file = Station::new(input("file", 8000, true));
    file.start(&parent, info("W", "DU"), None).unwrap();
    let (rx, tx) = queued(&mut f, 2);
    tx.send(Event::Error("unreadable".into())).unwrap();
    assert_eq!(file.drain(&rx, turn()).unwrap_err(), "unreadable");
    file.stop().unwrap();
}
