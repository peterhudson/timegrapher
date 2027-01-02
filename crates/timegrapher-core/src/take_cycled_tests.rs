use super::*;
use crate::amplitude::AmplitudeWindow;
use crate::beats::Beat;
use crate::power_reserve::{Ending, Source, SCHEMA};

const BPH: u32 = 28_800;
const SETTLE: f64 = 20.0;
const EACH: f64 = 60.0;
const TURN: f64 = 3.0;

/// The six positions' own rates (s/d) and amplitudes (degrees).
const OWN: [(Position, f64, f64); 6] = [
    (Position::CH, 6.0, 280.0),
    (Position::CB, 4.0, 276.0),
    (Position::H9, -3.0, 262.0),
    (Position::H6, -9.0, 254.0),
    (Position::H3, 3.0, 250.0),
    (Position::H12, -1.0, 246.0),
];

/// Visits round `over`, each the Settle then Each Position, a turn after
/// each, until `end_s`; the last is open.
fn visits(over: &[Position], end_s: f64) -> Vec<Visit> {
    let (mut at, mut out) = (0.0, Vec::new());
    for p in over.iter().cycle() {
        let to = at + SETTLE + EACH;
        out.push(Visit {
            position: p.common().into(),
            from_s: at,
            measure_from_s: at + SETTLE,
            to_s: (to < end_s).then_some(to),
            held: Vec::new(),
            left_out: None,
        });
        at = to + TURN;
        if at >= end_s {
            break;
        }
    }
    out
}

/// A watch at each position's own rate and amplitude inside its visits'
/// measured stretches, and at +300 s/d and 200° everywhere else.
fn made(visits: &[Visit], end_s: f64) -> BeatLog {
    made_at(BPH, visits, end_s)
}

/// [`made`], of a watch that beats at `bph`.
fn made_at(bph: u32, visits: &[Visit], end_s: f64) -> BeatLog {
    let measured = cycle::measured_in(visits, end_s);
    let at = |t: f64| {
        (measured.iter())
            .find(|m| m.1 <= t && t < m.2)
            .and_then(|m| OWN.iter().find(|o| o.0 == m.0))
            .map_or((300.0, 200.0), |o| (o.1, o.2))
    };
    let (mut t, mut beats) = (0.05, Vec::new());
    while t < end_s {
        beats.push(Beat {
            index: beats.len() as i64,
            time: t,
            quality: 1.0,
        });
        t += 3600.0 / f64::from(bph) * (1.0 - at(t).0 / 86_400.0);
    }
    let amplitude_windows = (0..(end_s / 2.0) as usize)
        .map(|i| {
            let start_s = 2.0 * i as f64;
            // As a window of real sound across an edge reads neither.
            let (a, b) = (at(start_s).1, at(start_s + 1.999).1);
            let deg = (a == b).then_some(a);
            AmplitudeWindow {
                start_s,
                end_s: start_s + 2.0,
                even_deg: deg,
                odd_deg: deg,
                beat_error_ms: Some(0.3),
                beat_error_unlock_ms: Some(0.3),
                even_unlock_ms: None,
                odd_unlock_ms: None,
                even_drop_ms: None,
                odd_drop_ms: None,
                extra: None,
                sound_1: [f32::NAN; 2],
            }
        })
        .collect();
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: end_s,
        bph,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows,
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    }
}

fn run(visits: Vec<Visit>, log: &BeatLog) -> Results {
    let (first, last) = (log.beats[0].time, log.beats.last().unwrap().time);
    Results {
        schema: SCHEMA.into(),
        started_utc: String::new(),
        position: String::new(),
        sound_kept: true,
        ending: Ending::ByHand,
        silent_s: None,
        noise_s: None,
        first_beat_s: first,
        last_beat_s: last,
        run_s: last - first,
        wind_s: 0.0,
        wind_h: None,
        pauses: Vec::new(),
        hours: Vec::new(),
        read_at: None,
        hours_read: None,
        times: None,
        source: Source::Test,
        cycle: Some(cycle::Cycled {
            positions: Vec::new(),
            settle_s: SETTLE,
            each_s: EACH,
            visits,
            pause_positions: Vec::new(),
            stopped_in: None,
            lost_s: None,
            hidden: Vec::new(),
        }),
    }
}

fn opened(log: BeatLog, masked: Vec<(f64, f64)>) -> OpenedEntry {
    OpenedEntry {
        recording: None,
        files: Vec::new(),
        kept: None,
        log,
        clock: None,
        clock_from: None,
        clock_ppm: None,
        clock_source: None,
        clock_applied: None,
        clock_known: None,
        recorded_on: None,
        read_from: None,
        usb_not_used: None,
        clock_text: None,
        breaks: Vec::new(),
        unlisted: None,
        masked,
        peak: None,
        bph_set: Some(BPH),
        unkept: None,
    }
}

fn settings() -> EntrySettings {
    EntrySettings {
        stream: StreamConfig::default(),
        card_clock: false,
        settle_s: None,
    }
}

fn entry(wind_h: Option<f64>) -> RecordingEntry {
    RecordingEntry {
        file: ".".into(),
        position: Some("DU".into()),
        settle_s: Some(0.0),
        wind_h,
        ..Default::default()
    }
}

fn read(v: Vec<Visit>, end_s: f64, masked: Vec<(f64, f64)>) -> CycledRead {
    let log = made(&v, end_s);
    let run = run(v, &log);
    read_cycled(opened(log, masked), &entry(Some(0.0)), &run, &settings())
}

fn six(end_s: f64) -> Vec<Visit> {
    visits(&OWN.map(|o| o.0), end_s)
}

/// Each position of an hour's run reads its own rate and amplitude, the
/// turns and Settles, at +300 s/d, in none (Norm 263 on #3440, test 1).
#[test]
fn each_position_reads_its_own_rate_and_amplitude() {
    let r = read(six(3600.0), 3600.0, Vec::new());
    assert!(r.left_out.is_empty(), "{:?}", r.left_out);
    let order: Vec<Position> = r.positions.iter().map(|p| p.position).collect();
    assert_eq!(order, OWN.map(|o| o.0), "in the order first visited");
    for (p, (position, rate, amplitude)) in r.positions.iter().zip(OWN) {
        let m = &p.measurement;
        let (s, deg) = (m.rate_s_per_day.unwrap(), m.amplitude_deg.unwrap());
        assert!((s - rate).abs() < 0.1, "{position:?}: {s} for {rate} s/d");
        assert!((deg - amplitude).abs() < 1.0, "{position:?}: {deg}°");
        assert!((7..=8).contains(&p.run.visits), "{:?}", p.run);
        assert!((p.run.length_h - 1.0).abs() < 0.001, "{:?}", p.run);
        assert_eq!(p.run.text, "over a 1 h run from full wind");
    }
}

/// Each position's reading says which input its take was recorded on, so the
/// change from another test of it can be given (#4878).
#[test]
fn each_position_says_the_input_its_take_was_recorded_on() {
    let card = crate::clockstore::InputId {
        id: None,
        port: None,
        name: "USB Mic".into(),
    };
    let v = six(3600.0);
    let log = made(&v, 3600.0);
    let opened = OpenedEntry {
        recorded_on: Some(card.clone()),
        ..opened(log, Vec::new())
    };
    let run = run(v, &opened.log);
    let r = read_cycled(opened, &entry(Some(0.0)), &run, &settings());
    let on: Vec<_> = (r.positions.iter())
        .map(|p| p.measurement.recorded_on.clone())
        .collect();
    assert_eq!(on, vec![Some(card); 6]);
}

/// The run a reading names: the visits read, and the middle of their time,
/// each weighted by its measured seconds. A visit's masked seconds, and
/// the silence after the last beat, are in neither.
#[test]
fn the_middle_weighs_each_visit_by_its_measured_seconds() {
    let v = visits(&[Position::CH, Position::CB], 240.0);
    // Dial Up is measured 20 to 80 s and 186 to 240 s.
    assert_eq!(v.len(), 3);
    let at = |r: &CycledRead| {
        let p = &r.positions[0];
        assert_eq!(p.position, Position::CH);
        (p.run.visits, p.run.middle_h.unwrap() * 3600.0)
    };
    let first = 0.05;
    let (n, mid) = at(&read(v.clone(), 240.0, Vec::new()));
    assert_eq!(n, 2);
    let want = (60.0 * 50.0 + 54.0 * 213.0) / 114.0 - first;
    assert!((mid - want).abs() < 0.2, "{mid} for {want}");
    // Its second visit masked whole: one visit, its middle.
    let (n, mid) = at(&read(v.clone(), 240.0, vec![(180.0, 240.0)]));
    assert_eq!(n, 1);
    assert!((mid - (50.0 - first)).abs() < 1e-6, "{mid}");
    // Stopped at 200 s, with the sound going on.
    let mut log = made(&v, 240.0);
    log.beats.retain(|b| b.time < 200.0);
    let stopped = run(v, &log);
    let r = read_cycled(opened(log, Vec::new()), &entry(None), &stopped, &settings());
    let (n, mid) = at(&r);
    let want = (60.0 * 50.0 + 14.0 * 193.0) / 74.0 - first;
    assert_eq!(n, 2);
    assert!((mid - want).abs() < 0.2, "{mid} for {want}");
    assert_eq!(r.positions[0].run.from_wind_h, None);
}

/// A pause in listening inside a visit moves the middle by the whole pause
/// for what was measured after it, and by none for what came before
/// (Norm 263 on #3592).
#[test]
fn a_pause_counts_where_it_fell_in_the_middle() {
    let v = visits(&[Position::CH, Position::CB], 240.0);
    let middle = |audio_s: f64| {
        let mut o = opened(made(&v, 240.0), Vec::new());
        let gap_s = 3600.0;
        o.breaks = vec![crate::breaks::Break { audio_s, gap_s }];
        let r = read_cycled(
            o,
            &entry(None),
            &run(v.clone(), &made(&v, 240.0)),
            &settings(),
        );
        r.positions[0].run.middle_h.unwrap() * 3600.0
    };
    // Dial Up is measured 20 to 80 s and 186 to 240 s; the pause is 2 s
    // from one end of its first visit, then of the other.
    let none = (60.0 * 50.0 + 54.0 * 213.0) / 114.0 - 0.05;
    for (at, after) in [(22.0, 58.0 + 54.0), (78.0, 2.0 + 54.0)] {
        let want = none + 3600.0 * after / 114.0;
        let mid = middle(at);
        assert!((mid - want).abs() < 5.0, "at {at} s: {mid} for {want}");
    }
}

/// A take on Auto with a gap in listening, a clock and its doubts: each
/// position's reading is corrected for the gap and the clock, is read
/// against the standard rate in reach of the one guessed, and names them
/// all, as an entry's does (Vernon 411 on #3592).
#[test]
fn each_reading_takes_the_gap_the_clock_and_the_doubts() {
    use crate::measure::Caveat;
    let end_s = 240.0;
    let v = visits(&[Position::CH, Position::CB], end_s);
    let mut log = made_at(17_280, &v, end_s);
    log.bph = 18_000;
    // The watch's beats are 50 ms later after the gap, at 50 s in Dial Up.
    for b in log.beats.iter_mut().filter(|b| b.time > 50.0) {
        b.time += 0.05;
    }
    let run = run(v, &log);
    let mut o = opened(log, vec![(10.0, 40.0)]);
    o.bph_set = None;
    o.breaks = vec![crate::breaks::Break {
        audio_s: 50.0,
        gap_s: 3600.0,
    }];
    let why = crate::breaks::Unlisted::Unreadable;
    o.unlisted = Some(why);
    o.clock = Some(crate::clock::ClockFit::fixed(10.0, end_s));
    o.clock_ppm = Some(10.0);
    o.clock_source = Some("a clock".into());
    o.usb_not_used = Some(UsbClock {
        ppm: 151.0,
        lines: 3,
        spread_ppm: 0.1,
    });
    let mut s = settings();
    s.stream.analysis.lift_known = false;
    let r = read_cycled(o, &entry(None), &run, &s);
    assert_eq!(r.log.bph, 17_280);
    assert_eq!(r.positions.len(), 2);
    for (p, own) in r.positions.iter().zip([6.0, 4.0]) {
        let m = &p.measurement;
        // A card 10 ppm fast makes the watch look 0.86 s/d slow.
        let (rate, want) = (m.rate_s_per_day.unwrap(), own + 0.864);
        assert!((rate - want).abs() < 0.1, "{rate} for {want}: {m:?}");
        assert_eq!(m.clock_ppm, Some(10.0));
        assert_eq!(m.clock_source.as_deref(), Some("a clock"));
        for c in [
            Caveat::LiftUnknown,
            Caveat::BreaksUnlisted { why },
            Caveat::UsbLinesNotUsed {
                ppm: 151.0,
                clock_disagrees: false,
            },
        ] {
            assert!(m.caveats.contains(&c), "{c:?}: {:?}", m.caveats);
        }
    }
    // Dial Up's first visit is masked to 40 s: its second is longer.
    assert_eq!(r.positions[0].shape_at, Some((186.0, 54.0)));
}

/// On Auto, a lock out of reach of every standard rate gives no position a
/// rate; at a set rate it does (Vernon 411 on #3592).
#[test]
fn a_lock_off_every_standard_rate_gives_no_position_a_rate() {
    let v = visits(&[Position::CH, Position::CB], 240.0);
    let rates = |bph_set: Option<u32>| {
        let mut log = made_at(23_000, &v, 240.0);
        log.bph = bph_set.unwrap_or(21_600);
        let run = run(v.clone(), &log);
        let mut o = opened(log, Vec::new());
        o.bph_set = bph_set;
        let r = read_cycled(o, &entry(None), &run, &settings());
        assert_eq!(r.positions.len(), 2);
        let rate = |p: &CycledPosition| p.measurement.rate_s_per_day;
        r.positions.iter().map(rate).collect::<Vec<_>>()
    };
    assert_eq!(rates(None), [None, None]);
    assert!(rates(Some(23_000)).iter().all(Option::is_some));
}

/// The seconds the E-STOP held and the settle after All Clear are in no
/// reading (test 4).
#[test]
fn what_the_e_stop_held_is_in_no_reading() {
    let mut v = visits(&[Position::CH, Position::CB], 260.0);
    // Dial Up held at 40 s; its settle after All Clear ended at 70 s, so
    // `made` runs the watch at +300 s/d over it.
    v[0].held = vec![(40.0, 70.0)];
    let r = read(v, 260.0, Vec::new());
    let up = &r.positions[0];
    let rate = up.measurement.rate_s_per_day.unwrap();
    assert!((rate - 6.0).abs() < 0.1, "{rate}");
    assert!((up.duration_s - 90.0).abs() < 1e-6, "{}", up.duration_s);
    assert!(up
        .measurement
        .amplitude_deg
        .is_some_and(|a| (a - 280.0).abs() < 1.0));
}

/// A run stopped in its last position's first Settle leaves that position
/// out as an entry that ended in its Settle; one stopped a few seconds
/// after it, with the seconds measured (test 5).
#[test]
fn a_position_with_too_little_is_left_out() {
    let over = [Position::CH, Position::CB];
    let r = read(visits(&over, 93.0), 93.0, Vec::new());
    assert_eq!(r.positions.len(), 1);
    let left = |why| CycledLeft {
        position: Position::CB,
        start_s: 83.0,
        end_s: 0.0,
        why,
    };
    let nothing = CycledLeft {
        end_s: 93.0,
        ..left(NoReading::Nothing)
    };
    assert_eq!(r.left_out, std::slice::from_ref(&nothing));
    assert_eq!(nothing.why.to_string(), "ended in Settle");
    let r = read(visits(&over, 108.0), 108.0, Vec::new());
    assert_eq!(r.positions.len(), 1);
    let [short] = &r.left_out[..] else {
        panic!("{:?}", r.left_out);
    };
    let (start, end) = (short.start_s, short.end_s);
    assert_eq!((short.position, start, end), (Position::CB, 83.0, 108.0));
    assert_eq!(
        short.why.to_string(),
        "5 s measured after settling, 10 s needed"
    );
}

/// A visit the stand slipped in is in no reading. A position whose every
/// visit was left out says why, not that too little was measured; one with
/// a visit that counts says what that one gave (#3415).
#[test]
fn a_position_the_stand_slipped_in_says_so() {
    use crate::power_reserve::LeftOut;
    let over = [Position::CH, Position::CB];
    // Dial Up from 0 and 166 s, Dial Down from 83 and 249 s.
    let mut v = visits(&over, 332.0);
    assert_eq!(v.len(), 4);
    v[0].left_out = Some(LeftOut::Moved);
    v[1].left_out = Some(LeftOut::NotRead);
    v[3].left_out = Some(LeftOut::Moved);
    let r = read(v.clone(), 332.0, Vec::new());
    assert_eq!(r.positions.len(), 1);
    let up = &r.positions[0];
    assert_eq!((up.position, up.run.visits), (Position::CH, 1));
    assert!((up.duration_s - 60.0).abs() < 1e-6, "{}", up.duration_s);
    let want = CycledLeft {
        position: Position::CB,
        start_s: 249.0,
        end_s: 329.0,
        why: NoReading::Slipped(LeftOut::Moved),
    };
    assert_eq!(r.left_out, [want]);
    assert_eq!(r.left_out[0].why.to_string(), "the stand moved during it");
    // Its first visit counts, and ended in its Settle.
    v[1].left_out = None;
    v[1].to_s = Some(100.0);
    let r = read(v, 332.0, Vec::new());
    let [left] = &r.left_out[..] else {
        panic!("{:?}", r.left_out);
    };
    assert_eq!((left.start_s, left.end_s), (83.0, 100.0));
    assert_eq!(left.why, NoReading::Nothing);
}

/// Each position's shape is measured inside one of its own visits: the
/// first with enough clear of masks, else the longest (test 6); a take kept
/// as its analysis alone gives its one shape to the position it is of.
#[test]
fn a_shape_is_measured_inside_its_own_positions_visits() {
    let v = six(1100.0);
    let r = read(v.clone(), 1100.0, Vec::new());
    for p in &r.positions {
        let (from, len) = p.shape_at.unwrap();
        let own = cycle::measured_in(&v, 1100.0)
            .into_iter()
            .any(|(q, a, b)| q == p.position && a <= from && from + len <= b);
        assert!(own, "{:?}: {from} s for {len} s", p.position);
    }
    assert_eq!(r.positions[0].shape_at, Some((20.0, 60.0)));
    let spans = [(20.0, 80.0), (200.0, 230.0), (300.0, 390.0)];
    assert_eq!(shape_in(&spans, &[(50.0, 60.0)]), Some((300.0, 60.0)));
    assert_eq!(shape_in(&spans[..2], &[(40.0, 60.0)]), Some((200.0, 30.0)));
    assert_eq!(shape_in(&[], &[]), None);
    let side = || session::ShapeSide {
        i12_ms: None,
        i13_ms: None,
        ratio13: None,
        ratio23: None,
        noise_ratio: None,
        sound1_found: 1.0,
        extra_pre: Vec::new(),
        extra_post: Vec::new(),
    };
    let kept = |from_s: f64, to_s: f64| analysis_take::StoredShape {
        recording: 0,
        from_s,
        to_s,
        summary: ShapeSummary {
            from_s: None,
            measured_s: to_s - from_s,
            even: side(),
            odd: side(),
        },
    };
    let given = kept_in(&kept(20.0, 80.0), &spans).unwrap();
    assert_eq!(given.from_s, Some(20.0));
    assert!(kept_in(&kept(0.0, 60.0), &spans).is_none(), "in a Settle");
}

/// Read apart: one entry reading the whole take of a cycle with visits,
/// and nothing else (test 7).
#[test]
fn only_one_whole_entry_of_a_cycle_is_read_apart() {
    let dir = std::env::temp_dir().join(format!("tg-cycled-run-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let of = |recordings: Vec<RecordingEntry>| Manifest {
        recordings,
        ..Default::default()
    };
    let one = of(vec![entry(None)]);
    let split = |m: &Manifest| cycled_run(&dir, m).unwrap().is_some();
    assert!(!split(&one), "no power-reserve.json");
    let v = six(200.0);
    let mut kept = run(v.clone(), &made(&v, 200.0));
    let mut keep = |cycle: Option<cycle::Cycled>| {
        kept.cycle = cycle;
        fs::write(dir.join(power_reserve::FILE), kept.to_json()).unwrap();
    };
    keep(None);
    assert!(!split(&one), "a run in one position");
    let cycled = run(v, &made(&[], 200.0)).cycle.unwrap();
    keep(Some(cycle::Cycled {
        visits: Vec::new(),
        ..cycled.clone()
    }));
    assert!(!split(&one), "no visits");
    keep(Some(cycled));
    assert!(split(&one));
    let bare = || RecordingEntry {
        settle_s: None,
        ..entry(None)
    };
    assert!(split(&of(vec![bare()])));
    assert!(!split(&of(vec![entry(None), entry(None)])), "several");
    let with = |change: fn(&mut RecordingEntry)| {
        let mut e = entry(None);
        change(&mut e);
        of(vec![e])
    };
    for m in [
        with(|e| e.start_s = Some(0.0)),
        with(|e| e.end_s = Some(90.0)),
        with(|e| e.settle_s = Some(5.0)),
        with(|e| e.measure_s = Some(60.0)),
        with(|e| e.file = "part.flac".into()),
    ] {
        assert!(!split(&m), "{:?}", m.recordings[0]);
    }
    // Times at the top of the session file are its entry's, unless the
    // entry gives its own.
    let top = |settle_s, measure_s, e: RecordingEntry| Manifest {
        settle_s,
        measure_s,
        ..of(vec![e])
    };
    assert!(!split(&top(None, Some(60.0), entry(None))));
    assert!(!split(&top(Some(12.0), None, bare())));
    assert!(split(&top(Some(0.0), None, bare())));
    assert!(split(&top(Some(12.0), None, entry(None))));
    fs::write(dir.join(power_reserve::FILE), "bad").unwrap();
    assert!(cycled_run(&dir, &one).is_err(), "unreadable is said");
    fs::remove_dir_all(&dir).unwrap();
}

/// A Cycle's take was a test of the positions it was set to go round, each
/// once, read or not; a run in one position was of no test (#3727).
#[test]
fn a_cycles_take_says_which_positions_it_was_of() {
    let dir = std::env::temp_dir().join(format!("tg-cycled-of-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let m = Manifest {
        recordings: vec![entry(None)],
        ..Default::default()
    };
    let of = |set: &[Position], v: Vec<Visit>| {
        let mut kept = run(v.clone(), &made(&v, 200.0));
        let codes = set.iter().map(|p| p.common().to_string()).collect();
        kept.cycle.as_mut().unwrap().positions = codes;
        fs::write(dir.join(power_reserve::FILE), kept.to_json()).unwrap();
        test_positions(&dir, &m).unwrap()
    };
    use Position::{H1h30, CB, CH};
    let two = [CB, H1h30];
    assert_eq!(of(&two, visits(&two, 200.0)), Some(two.to_vec()));
    // Stopped before it reached the last of them.
    assert_eq!(
        of(&[CB, H1h30, CH], visits(&two, 160.0)),
        Some(vec![CB, H1h30, CH])
    );
    let again = [CB, H1h30, CB, CH];
    assert_eq!(of(&again, visits(&again, 200.0)), Some(vec![CB, H1h30, CH]));
    assert_eq!(of(&[CB], visits(&[CB], 200.0)), None);
    fs::remove_dir_all(&dir).unwrap();
}

/// A take the stand turned to the cycle's first position after it had
/// begun has an entry before it, for the position it left: read apart all
/// the same, that entry in no reading (Norm 263 on #3440, tests 3 to 5).
#[test]
fn a_run_begun_after_its_take_is_read_apart() {
    let dir = std::env::temp_dir().join(format!("tg-cycled-late-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    // Dial Up reached at 5.9 s, settled at 25.9 s.
    let mut late = six(200.0);
    for v in &mut late {
        v.from_s += 5.9;
        v.measure_from_s += 5.9;
        v.to_s = v.to_s.map(|t| t + 5.9);
    }
    let split = |m: &Manifest, visits: &[Visit]| {
        let kept = run(visits.to_vec(), &made(&[], 200.0));
        fs::write(dir.join(power_reserve::FILE), kept.to_json()).unwrap();
        cycled_run(&dir, m).unwrap().is_some()
    };
    let with = |change: fn(&mut RecordingEntry, &mut RecordingEntry)| {
        let mut before = RecordingEntry {
            position: Some("CR".into()),
            start_s: Some(0.0),
            end_s: Some(5.9),
            ..entry(None)
        };
        let mut first = RecordingEntry {
            start_s: Some(25.9),
            ..entry(None)
        };
        change(&mut before, &mut first);
        Manifest {
            recordings: vec![before, first],
            ..Default::default()
        }
    };
    let app = with(|_, _| {});
    assert!(split(&app, &late));
    // The Watches list names the run's positions, not the one left.
    let results = run(late.clone(), &made(&[], 200.0));
    let listed = positions_measured(&app, &results).unwrap();
    assert_eq!(listed, ["DU", "DD", "CD"]);
    // Turned on, though only one was measured by its end; held in one.
    let two = run(late[..2].to_vec(), &made(&[], 85.0));
    assert_eq!(positions_measured(&app, &two).unwrap(), ["DU"]);
    let held = run(late[..1].to_vec(), &made(&[], 200.0));
    assert_eq!(positions_measured(&app, &held), None);
    let [left] = &before_run(&app).collect::<Vec<_>>()[..] else {
        panic!("one position before the run");
    };
    assert_eq!(
        (left.position, left.start_s, left.end_s),
        (Position::H12, 0.0, 5.9)
    );
    assert_eq!(left.why.to_string(), "before the run began");
    // Left at once, so it read nothing already.
    let at_once = with(|b, _| b.start_s = Some(5.9));
    assert!(split(&at_once, &late));
    assert_eq!(before_run(&at_once).next().unwrap().start_s, 0.0);
    // Moved by hand before the stand arrived: two positions before the run.
    let mut twice = with(|b, _| b.end_s = Some(3.0));
    let moved = RecordingEntry {
        position: Some("CU".into()),
        start_s: Some(5.9),
        end_s: Some(5.9),
        ..entry(None)
    };
    twice.recordings.insert(1, moved);
    assert!(split(&twice, &late));
    let left: Vec<_> = (before_run(&twice))
        .map(|l| (l.position, l.start_s, l.end_s))
        .collect();
    assert_eq!(left, [(Position::H12, 0.0, 3.0), (Position::H3, 3.0, 5.9)]);
    // The first visit held in its Settle, left out for a slip, or stopped
    // in its Settle.
    for change in [
        (|v| v[0].held = vec![(10.0, 40.0)]) as fn(&mut Vec<Visit>),
        |v| v[0].left_out = Some(power_reserve::LeftOut::Moved),
        |v| v.truncate(1),
    ] {
        let mut visits = late.clone();
        change(&mut visits);
        assert!(split(&app, &visits), "{visits:?}");
    }
    assert!(split(&with(|_, e| e.start_s = Some(15.0)), &late));
    // The file's times a few hundredths off the visits'.
    let rounded = with(|b, e| {
        b.end_s = Some(5.95);
        e.start_s = Some(25.96);
    });
    assert!(split(&rounded, &late));
    assert!(split(&with(|_, e| e.start_s = Some(5.84)), &late));
    // Any other times are read as they are written.
    for m in [
        with(|_, e| e.start_s = Some(26.2)),
        with(|_, e| e.start_s = Some(5.7)),
        with(|_, e| e.start_s = None),
        with(|_, e| e.end_s = Some(90.0)),
        with(|_, e| e.measure_s = Some(60.0)),
        with(|_, e| e.position = Some("DD".into())),
        with(|b, _| b.end_s = Some(6.1)),
        with(|b, _| b.end_s = None),
        with(|b, _| b.settle_s = Some(2.0)),
        with(|b, _| b.file = "part.flac".into()),
    ] {
        assert!(!split(&m, &late), "{:?}", m.recordings);
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// The readings `r` gives, as `session` puts them together.
fn readings_of(r: CycledRead) -> Vec<session::Reading> {
    let bph = r.log.bph;
    (r.positions.into_iter())
        .map(|p| session::Reading {
            label: ".".into(),
            position: p.position,
            wind_h: None,
            date: None,
            notes: None,
            duration_s: p.duration_s,
            bph,
            bph_set: Some(bph),
            bph_set_from: None,
            run: Some(p.run),
            complication: None,
            measurement: p.measurement,
            cycles: Vec::new(),
            shape: None,
            reference: None,
            temperature: None,
        })
        .collect()
}

/// A run through the upright positions gives one Dynamic Poise fit, named
/// by the run, and its lists say the note (Vernon 411 on #3592).
#[test]
fn a_runs_dynamic_poise_is_named_by_the_run() {
    let one = readings_of(read(six(1100.0), 1100.0, Vec::new())).remove(0);
    let upright = Position::UPRIGHT.map(|position| {
        let deg = position.top_deg().unwrap();
        let mut r = session::Reading {
            position,
            ..one.clone()
        };
        r.measurement.rate_s_per_day = Some(4.0 + 6.0 * deg.to_radians().cos());
        r.measurement.amplitude_deg = Some(180.0);
        r
    });
    let fits = crate::poise::by_state(&upright);
    let [fit] = &fits[..] else {
        panic!("one fit: {fits:?}");
    };
    assert_eq!(fit.wind_h, None);
    assert_eq!(fit.words(), "over an 18 min run from full wind");
    let csv = crate::csv_report::poise(&Default::default(), &upright, &Position::UPRIGHT, ',');
    assert!(csv.contains(RUN_NOTE), "{csv}");
    let text = crate::text_report::poise(&Default::default(), &upright);
    let words: Vec<&str> = text.split_whitespace().collect();
    assert!(words.join(" ").contains(RUN_NOTE), "{text}");
}

/// A cycled run's readings have no state of wind: grouped with each other,
/// never with full wind, and named by the run, with the note beside them
/// (tests 3 and 8).
#[test]
fn a_cycled_runs_readings_are_of_no_state_of_wind() {
    let readings = readings_of(read(six(1100.0), 1100.0, Vec::new()));
    let report = session::evaluate(&readings);
    let [state] = &report.states[..] else {
        panic!("one state: {:?}", report.states);
    };
    assert_eq!(state.wind_h, None);
    assert_eq!(state.words(), "over an 18 min run from full wind");
    assert_eq!(
        report.position_lines[0].name,
        "Over an 18 min run from full wind"
    );
    assert!(report.isochronism.is_empty() && report.ie.is_none() && report.im.is_none());
    assert!(state.x.is_some() && state.d_rate.is_some());
    assert!((state.dvh_rate.unwrap() - (-2.5 - 5.0)).abs() < 0.1);
    assert!(state.dvh_amplitude.is_some());
    assert_eq!(report.run_note, Some(RUN_NOTE));
    let full = session::Reading {
        wind_h: Some(0.0),
        run: None,
        ..readings[0].clone()
    };
    let mixed = [&readings[..], std::slice::from_ref(&full)].concat();
    let mixed = session::evaluate(&mixed);
    assert_eq!(mixed.states.len(), 2, "never pooled with full wind");
    assert!(mixed.isochronism.is_empty() && mixed.ie.is_none());
    let plain = session::evaluate(&[full]);
    assert_eq!(plain.run_note, None);
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json.get("run_note").is_none() && json["states"][0].get("run").is_none());
    let json = serde_json::to_value(&readings[0]).unwrap();
    assert!(json["wind_h"].is_null());
    assert_eq!(json["run"]["from_wind_h"], 0.0);
    assert_eq!(json["run"]["text"], "over an 18 min run from full wind");
}

/// A cycled run with its first hour's sound or a middle one's gone says so, as
/// its visits count from the whole take's start (#4254); one with all of it,
/// or in one position, is read.
#[test]
fn a_cycled_run_with_an_hour_gone_is_not_read() {
    let dir = std::env::temp_dir().join(format!("tg-cycled-gone-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let v = six(200.0);
    let mut several = run(v.clone(), &made(&v, 200.0));
    several.cycle.as_mut().unwrap().positions = vec!["DU".into(), "DD".into(), "CD".into()];
    let mut one = several.clone();
    one.cycle = None;
    let files = ["a.wav", "b.wav", "c.wav"];
    let about = serde_json::json!({"sample_rate": 8000, "segments": files});
    fs::write(dir.join(crate::take::RECORD), about.to_string()).unwrap();
    for f in files {
        fs::write(dir.join(f), "").unwrap();
    }
    let read = |r: &Results| {
        fs::write(dir.join(power_reserve::FILE), r.to_json()).unwrap();
        power_reserve::read_in(&dir)
    };
    assert!(read(&several).unwrap().is_some());
    for gone in ["a.wav", "b.wav"] {
        fs::remove_file(dir.join(gone)).unwrap();
        let why = read(&several).unwrap_err();
        assert!(why.contains(crate::recorder::SOUND_GONE), "{gone}: {why}");
        assert!(read(&one).unwrap().is_some(), "{gone}");
        fs::write(dir.join(gone), "").unwrap();
    }
    let _ = fs::remove_dir_all(&dir);
}
