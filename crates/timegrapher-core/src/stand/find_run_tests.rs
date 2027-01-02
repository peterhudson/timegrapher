//! Find, run: every microphone's sound placed on one clock and cut to the
//! same fixed quiet either side of the moves, so the pairing and the
//! margin don't hang on when each microphone opened or how long it
//! listened.
//!
//! The microphones are simulated ([`super::super::find::tests::mic`]: a
//! ticking watch, and on the stand's own microphone the servo's moves),
//! handed in as blocks that arrive a little after their sound, as a live
//! input's do. The stand's wiggle is simulated too: it says when each move
//! was, by the wall clock, as [`pairing::wiggle_moves`] does.

use super::*;
use crate::stand::find::tests::mic;
use std::cell::RefCell;
use std::rc::Rc;

const FS: u32 = 48_000;

/// The wall time the simulated wiggle starts at, seconds since the epoch.
const T0: f64 = 1_800_000_000.0;

fn wall(t: f64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs_f64(t)
}

/// The moves of [`WIGGLES`] wiggles from `at` (wall seconds): each move
/// 0.15 s, 0.5 s apart, as `stand wiggle` makes them.
fn wiggle_at(at: f64) -> Vec<Range<f64>> {
    let mut t = at;
    (0..2 * WIGGLES)
        .map(|_| {
            let m = t..t + 0.15;
            t += 0.65;
            m
        })
        .collect()
}

/// A simulated microphone: its sound from `origin` (wall seconds), opened
/// at `opened`, heard until `closed`, its blocks of `block` samples each arriving `late` seconds
/// after their last sample. Its sound is made when it is asked for, from
/// the moves the wiggle made by then: `servo_db` over its noise on its
/// own stand's moves (None: it hears none of them).
struct Mic {
    seed: u64,
    origin: f64,
    opened: f64,
    closed: f64,
    block: usize,
    late: f64,
    servo_db: Option<f64>,
    moves: Rc<RefCell<Vec<Range<f64>>>>,
    lost: bool,
    /// How many times it is asked before its first sound comes in.
    silent: u32,
}

impl Listener for Mic {
    fn started(&mut self) -> bool {
        if self.silent == 0 {
            return true;
        }
        self.silent -= 1;
        false
    }

    fn heard(self: Box<Self>) -> Result<Sound, String> {
        if self.lost {
            return Err("it lost 480 frames of sound".into());
        }
        let own: Vec<Range<f64>> = (self.moves.borrow().iter())
            .map(|m| m.start - self.origin..m.end - self.origin)
            .collect();
        let a = mic(self.seed, &own, self.closed - self.origin, self.servo_db);
        let skip = ((self.opened - self.origin) * f64::from(FS)).round() as usize;
        let blocks = (a.samples[skip..].chunks(self.block).enumerate())
            .map(|(k, c)| Block {
                samples: c.to_vec(),
                at: wall(
                    self.opened + ((k * self.block + c.len()) as f64 / f64::from(FS)) + self.late,
                ),
            })
            .collect();
        Ok(Sound {
            blocks,
            sample_rate: FS,
        })
    }
}

/// Three microphones as `find_stand` would hand them in, the second on
/// the stand: opened at their own moments and with their own delays, the
/// wiggle starting [`SLACK_S`] + [`QUIET_BEFORE_S`] after the first opened.
fn three(moves: &Rc<RefCell<Vec<Range<f64>>>>, opened: [f64; 3]) -> Vec<Box<dyn Listener>> {
    from(
        moves,
        opened,
        opened.iter().copied().fold(f64::INFINITY, f64::min),
    )
}

/// [`three`], each microphone's sound made from `origin` on.
fn from(
    moves: &Rc<RefCell<Vec<Range<f64>>>>,
    opened: [f64; 3],
    origin: f64,
) -> Vec<Box<dyn Listener>> {
    let end = T0 + 2.0 * f64::from(WIGGLES) * 0.65 + QUIET_AFTER_S + SLACK_S + 1.0;
    (0..3)
        .map(|i| {
            Box::new(Mic {
                seed: i as u64 + 1,
                origin,
                opened: opened[i],
                closed: end,
                block: [480, 4800, 1024][i],
                late: [0.004, 0.03, 0.011][i],
                servo_db: (i == 1).then_some(6.0),
                moves: moves.clone(),
                lost: false,
                silent: 0,
            }) as Box<dyn Listener>
        })
        .collect()
}

/// The wiggle as `listen` asks for it: [`WIGGLES`] wiggles from [`T0`],
/// noted for the microphones.
fn wiggle(
    moves: &Rc<RefCell<Vec<Range<f64>>>>,
) -> impl FnOnce(u32) -> Result<Vec<Range<SystemTime>>, WiggleFault> + '_ {
    move |n| {
        assert_eq!(n, WIGGLES);
        let m = wiggle_at(T0);
        *moves.borrow_mut() = m.clone();
        Ok(m.iter().map(|r| wall(r.start)..wall(r.end)).collect())
    }
}

/// The microphone on the stand is paired, whichever opened first and
/// whatever each block's delay: the moves are found in every sound at the
/// time they were made.
#[test]
fn the_stands_own_microphone_is_paired_on_one_clock() {
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    for opened in [
        [before, before, before],
        [before, before + 0.3, before + 0.1],
        [before + 0.4, before, before + 0.2],
    ] {
        let moves = Rc::new(RefCell::new(Vec::new()));
        let mut waits = Vec::new();
        let f = (listen(three(&moves, opened), wiggle(&moves), |d| waits.push(d)).unwrap()).finding;
        assert_eq!(f.input(), Some(1), "{opened:?}: {f:?}");
        assert_eq!(
            waits,
            [
                Duration::from_secs_f64(SLACK_S + QUIET_BEFORE_S),
                Duration::from_secs_f64(QUIET_AFTER_S + SLACK_S)
            ]
        );
    }
}

/// A microphone that listened a minute before the stand moved sets its
/// chance from the same quiet as one that opened just in time: Find hears
/// [`QUIET_BEFORE_S`] before the first move and [`QUIET_AFTER_S`] after
/// the last, never more (Norm 206 on #3161: the chance grows with the
/// quiet it comes from).
#[test]
fn the_margin_comes_from_the_same_quiet_however_long_the_microphones_listened() {
    // The same sound, heard from 60 s before or just in time.
    let origin = T0 - SLACK_S - QUIET_BEFORE_S - 60.0;
    let chance = |early: f64| {
        let moves = Rc::new(RefCell::new(Vec::new()));
        let at = T0 - SLACK_S - QUIET_BEFORE_S - early;
        match listen(from(&moves, [at; 3], origin), wiggle(&moves), |_| {})
            .unwrap()
            .finding
        {
            Finding::Paired(p) => (p.chance_db, p.next.map(|n| n.margin_db)),
            f => panic!("{f:?}"),
        }
    };
    assert_eq!(chance(0.0), chance(60.0));
}

/// Each sound is cut to the stretch asked for and every microphone heard,
/// and the stretch starts where the latest microphone's sound does; a
/// block that came in late doesn't move a microphone's sound later.
#[test]
fn every_sound_is_cut_to_the_stretch_all_heard() {
    let sound = |opened: f64, len_s: f64, late: &[f64]| {
        let n = (len_s * f64::from(FS)) as usize;
        let block = n / late.len();
        Sound {
            blocks: (late.iter().enumerate())
                .map(|(k, l)| Block {
                    samples: (0..block).map(|j| (k * block + j) as f32).collect(),
                    at: wall(opened + ((k + 1) * block) as f64 / f64::from(FS) + l),
                })
                .collect(),
            sample_rate: FS,
        }
    };
    // Opened at T0 and T0 + 1, 20 s each; the first's first block late.
    let a = sound(T0, 20.0, &[0.2, 0.01, 0.01, 0.05]);
    let b = sound(T0 + 1.0, 20.0, &[0.02, 0.02]);
    let (audios, start) = aligned(&[a.clone(), b.clone()], T0 - 5.0..T0 + 12.0);
    assert!((start - (T0 + 1.02)).abs() < 1e-6, "{}", start - T0);
    for x in &audios {
        assert_eq!(x.samples.len(), (10.98 * f64::from(FS)).round() as usize);
    }
    // The first sample of each is its sound at `start`.
    assert_eq!(audios[0].samples[0], (1.01 * f64::from(FS)) as f32);
    assert_eq!(audios[1].samples[0], 0.0);
    // Inside both, the span asked for wins.
    let (audios, start) = aligned(&[a, b], T0 + 4.0..T0 + 9.0);
    assert!((start - (T0 + 4.0)).abs() < 1e-6);
    assert_eq!(audios[1].samples.len(), 5 * FS as usize);
    // No stretch all heard: nothing.
    let late = sound(T0 + 30.0, 2.0, &[0.0]);
    let (audios, _) = aligned(&[sound(T0, 2.0, &[0.0]), late], T0..T0 + 40.0);
    assert!(audios.iter().all(|a| a.samples.is_empty()));
}

/// A microphone that lost sound, or a stand that didn't move, is a fault,
/// never a finding: and a stand that didn't move isn't listened to after.
#[test]
fn a_lost_microphone_or_a_stand_that_didnt_move_is_a_fault() {
    let moves = Rc::new(RefCell::new(Vec::new()));
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    let mut mics = three(&moves, [before; 3]);
    mics[2] = Box::new(Mic {
        seed: 3,
        origin: before,
        opened: before,
        closed: T0 + 10.0,
        block: 480,
        late: 0.0,
        servo_db: None,
        moves: moves.clone(),
        lost: true,
        silent: 0,
    });
    assert_eq!(
        listen(mics, wiggle(&moves), |_| {}),
        Err(FindFault::Listen {
            input: 2,
            detail: "it lost 480 frames of sound".into()
        })
    );
    let fault = WiggleFault {
        words: "the stand didn't move",
        detail: "servo on bus ID 2 didn't answer".into(),
    };
    let mut waits = 0;
    let got = listen(
        three(&moves, [before; 3]),
        |_| Err(fault.clone()),
        |_| waits += 1,
    );
    assert_eq!(got, Err(FindFault::Wiggle(fault)));
    assert_eq!(waits, 1, "listened on after the stand failed");
}

/// Two stands heard loudest on one microphone pair with neither; the rest
/// keep theirs.
#[test]
fn two_stands_on_one_microphone_pair_with_neither() {
    assert_eq!(
        one_each(&[Some(1), Some(1), Some(0), None, Some(2)]),
        [None, None, Some(0), None, Some(2)]
    );
    assert_eq!(one_each(&[]), Vec::<Option<usize>>::new());
}

/// A microphone that started after the quiet began, or stopped before it
/// ended, is a fault: Find never decides on less quiet than the schedule
/// (Norm 211 on #3181). Late by less than [`SLACK_S`] is still the whole
/// quiet, and pairs.
#[test]
fn a_microphone_short_of_the_quiet_is_a_fault_never_a_shorter_quiet() {
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    let run = |opened: [f64; 3]| {
        let moves = Rc::new(RefCell::new(Vec::new()));
        listen(three(&moves, opened), wiggle(&moves), |_| {})
    };
    assert_eq!(
        run([before, before + 0.4, before]).unwrap().finding.input(),
        Some(1)
    );
    assert_eq!(
        run([before, before + 1.0, before]),
        Err(FindFault::Listen {
            input: 1,
            detail: "it started 0.5 s late".into()
        })
    );
    // Stopped 1 s into the quiet after the last move.
    let moves = Rc::new(RefCell::new(Vec::new()));
    let mut mics = three(&moves, [before; 3]);
    let last_end = T0 + 2.0 * f64::from(WIGGLES) * 0.65 - 0.5;
    mics[2] = Box::new(Mic {
        seed: 3,
        origin: before,
        opened: before,
        closed: last_end + 1.0,
        block: 480,
        late: 0.0,
        servo_db: None,
        moves: moves.clone(),
        lost: false,
        silent: 0,
    });
    assert_eq!(
        listen(mics, wiggle(&moves), |_| {}),
        Err(FindFault::Listen {
            input: 2,
            detail: format!("its sound ended {:.1} s early", QUIET_AFTER_S - 1.0)
        })
    );
}

/// The quiet starts only once every microphone is sending: one slow to
/// send its first sound (as through the system's sound server, Walter 218
/// on #3181) is waited for, up to [`START_MAX_S`], and one that sends
/// nothing in that time is dropped, named with why, and Find goes on
/// without it (#3307).
#[test]
fn the_quiet_starts_once_every_microphone_is_sending() {
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    let poll = Duration::from_secs_f64(START_POLL_S);
    let slow = |silent: u32| {
        let moves = Rc::new(RefCell::new(Vec::new()));
        let mut mics = three(&moves, [before; 3]);
        mics[1] = Box::new(Mic {
            seed: 2,
            origin: before,
            opened: before,
            closed: T0 + 2.0 * f64::from(WIGGLES) * 0.65 + QUIET_AFTER_S + SLACK_S + 1.0,
            block: 4800,
            late: 0.03,
            servo_db: Some(6.0),
            moves: moves.clone(),
            lost: false,
            silent,
        });
        let mut waits = Vec::new();
        let got = listen(mics, wiggle(&moves), |d| waits.push(d));
        (got, waits)
    };
    let (got, waits) = slow(30);
    assert_eq!(got.unwrap().finding.input(), Some(1));
    assert_eq!(waits.len(), 32);
    assert!(waits[..30].iter().all(|w| *w == poll), "{waits:?}");
    assert_eq!(waits[30], Duration::from_secs_f64(SLACK_S + QUIET_BEFORE_S));
    // Its first sound on the last look still starts the quiet.
    let most = (START_MAX_S / START_POLL_S).round() as u32;
    let (got, waits) = slow(most);
    assert_eq!(got.unwrap().finding.input(), Some(1));
    assert_eq!(waits.len(), most as usize + 2);
    let (got, waits) = slow(most + 1);
    let got = got.unwrap();
    assert_eq!(got.dropped, [(1, "it sent no sound in 5 s".to_string())]);
    assert_eq!(got.finding.input(), None, "{got:?}");
    assert_eq!(waits.len(), most as usize + 2, "the stand didn't move");
}

/// A microphone that never sends (a computer's own analog input with
/// nothing plugged in, #3307) is left out, and the stand is still paired
/// with the microphone that hears it, named by its place in the list
/// given; with every microphone silent, the first is the fault.
#[test]
fn a_dead_microphone_is_left_out_and_the_rest_still_pair() {
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    let dead = |moves: &Rc<RefCell<Vec<Range<f64>>>>, seed| {
        Box::new(Mic {
            seed,
            origin: before,
            opened: before,
            closed: T0 + 10.0,
            block: 480,
            late: 0.0,
            servo_db: None,
            moves: moves.clone(),
            lost: false,
            silent: u32::MAX,
        }) as Box<dyn Listener>
    };
    let moves = Rc::new(RefCell::new(Vec::new()));
    let mut mics = three(&moves, [before; 3]);
    mics[0] = dead(&moves, 1);
    let got = listen(mics, wiggle(&moves), |_| {}).unwrap();
    assert_eq!(got.finding.input(), Some(1), "{got:?}");
    assert_eq!(got.dropped, [(0, "it sent no sound in 5 s".to_string())]);
    match got.finding {
        Finding::Paired(p) => assert_eq!(p.next.map(|n| n.input), Some(2)),
        f => panic!("{f:?}"),
    }
    let moves = Rc::new(RefCell::new(Vec::new()));
    let mut moved = false;
    let got = listen(
        vec![dead(&moves, 1), dead(&moves, 2)],
        |_| {
            moved = true;
            Ok(Vec::new())
        },
        |_| {},
    );
    assert_eq!(
        got,
        Err(FindFault::Listen {
            input: 0,
            detail: "it sent no sound in 5 s".into()
        })
    );
    assert!(!moved, "the stand moved with nothing listening");
}

/// A microphone that won't open is left out before anything listens, and
/// the stand is still paired with the one that hears it, by its place in
/// the list given; with none that opens, the first is the fault and the
/// stand never moves (#3307).
#[test]
fn a_microphone_that_wont_open_is_left_out() {
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    let moves = Rc::new(RefCell::new(Vec::new()));
    let heard = RefCell::new(three(&moves, [before; 3]).into_iter());
    let open = |m: &str| match m {
        "hda" => Err("the device is busy".to_string()),
        _ => heard.borrow_mut().next().ok_or_else(String::new),
    };
    let got = opened(&["a", "hda", "stand", "c"], open, wiggle(&moves), |_| {}).unwrap();
    assert_eq!(got.dropped, [(1, "the device is busy".to_string())]);
    match &got.finding {
        Finding::Paired(p) => {
            assert_eq!(p.input, 2);
            assert_eq!(p.next.as_ref().map(|n| n.input), Some(3));
        }
        f => panic!("{f:?}"),
    }
    let id = StandId::new(crate::stand::port::ControllerKey::Sim(1), 1, 2);
    let got = find_stand(&id, &["a", "b"], &Default::default(), |m| {
        Err(format!("{m} is busy"))
    });
    assert_eq!(
        got,
        Err(FindFault::Listen {
            input: 0,
            detail: "a is busy".into()
        })
    );
}

/// A fault after a microphone was left out names the microphone by its
/// place in the list given, never by its place among those left (Vernon
/// 372): the tile says which one to look at.
#[test]
fn a_fault_after_a_drop_names_the_microphone_given() {
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    let late = "it started 0.5 s late".to_string();
    // [dead, A, B], A started 1 s late: A, input 1.
    let moves = Rc::new(RefCell::new(Vec::new()));
    let mut mics = three(&moves, [before, before + 1.0, before]);
    mics[0] = silent_mic(&moves, 1);
    assert_eq!(
        listen(mics, wiggle(&moves), |_| {}),
        Err(FindFault::Listen {
            input: 1,
            detail: late.clone()
        })
    );
    // ["busy", A, B, C], B opened late: B, input 2.
    let moves = Rc::new(RefCell::new(Vec::new()));
    let heard = RefCell::new(three(&moves, [before, before + 1.0, before]).into_iter());
    let open = |m: &str| match m {
        "busy" => Err("the device is busy".to_string()),
        _ => heard.borrow_mut().next().ok_or_else(String::new),
    };
    assert_eq!(
        opened(&["busy", "a", "b", "c"], open, wiggle(&moves), |_| {}),
        Err(FindFault::Listen {
            input: 2,
            detail: late
        })
    );
}

/// A Couldn't Tell after a microphone was left out names its microphones
/// by their place in the list given, as the log words them with the
/// caller's names (Vernon 372).
#[test]
fn a_couldnt_tell_after_a_drop_names_the_microphones_given() {
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    let moves = Rc::new(RefCell::new(Vec::new()));
    // [dead, A, B]: neither A nor B is on the stand.
    let mut quiet = three(&moves, [before; 3]).into_iter();
    let (a, _, b) = (quiet.next(), quiet.next(), quiet.next());
    let mics = vec![silent_mic(&moves, 9), a.unwrap(), b.unwrap()];
    let got = listen(mics, wiggle(&moves), |_| {}).unwrap();
    match got.finding {
        Finding::CouldntTell(Doubt::NotHeard { input, .. }) => assert_eq!(input, 2),
        f => panic!("{f:?}"),
    }
    // Every input a doubt names is given back, both of a two-input one.
    let to = |i: usize| i + 10;
    let pairs = [
        (
            Doubt::TooLittleQuiet {
                input: 1,
                windows: 3,
            },
            Doubt::TooLittleQuiet {
                input: 11,
                windows: 3,
            },
        ),
        (
            Doubt::NotLoudestEveryMove {
                input: 1,
                other: 2,
                moves_lost: 1,
            },
            Doubt::NotLoudestEveryMove {
                input: 11,
                other: 12,
                moves_lost: 1,
            },
        ),
        (
            Doubt::NoClearMargin {
                input: 1,
                next: 2,
                rise_db: 3.0,
                next_db: 2.5,
                margin_db: 1.0,
            },
            Doubt::NoClearMargin {
                input: 11,
                next: 12,
                rise_db: 3.0,
                next_db: 2.5,
                margin_db: 1.0,
            },
        ),
        (Doubt::NoMicrophone, Doubt::NoMicrophone),
        (
            Doubt::TooFewMoves { moves: 2 },
            Doubt::TooFewMoves { moves: 2 },
        ),
    ];
    for (d, want) in pairs {
        assert_eq!(
            renumbered(Finding::CouldntTell(d), to),
            Finding::CouldntTell(want)
        );
    }
}

/// A microphone that never sends.
fn silent_mic(moves: &Rc<RefCell<Vec<Range<f64>>>>, seed: u64) -> Box<dyn Listener> {
    let before = T0 - SLACK_S - QUIET_BEFORE_S;
    Box::new(Mic {
        seed,
        origin: before,
        opened: before,
        closed: T0 + 10.0,
        block: 480,
        late: 0.0,
        servo_db: None,
        moves: moves.clone(),
        lost: false,
        silent: u32::MAX,
    })
}

/// A live input as Find takes it: a replayed empty file whose events are
/// then sent by the test, as the app's tests stand in for a microphone.
fn live(tag: &str) -> (Live, std::sync::mpsc::Sender<Event>) {
    let dir = std::env::temp_dir().join(format!("otg-find-live-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("empty-input.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: FS,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    hound::WavWriter::create(&path, spec)
        .unwrap()
        .finalize()
        .unwrap();
    let mut capture = crate::capture::replay_file(&path).unwrap();
    // End comes once the reader has closed the file: wait for it before
    // the channel is swapped, so no reader thread races the cleanup.
    let end = capture.rx.recv_timeout(Duration::from_secs(60)).unwrap();
    assert!(matches!(end, Event::End), "{end:?}");
    let (tx, rx) = std::sync::mpsc::channel();
    capture.rx = rx;
    capture.is_file = false;
    let _ = std::fs::remove_dir_all(&dir);
    let live = Live {
        capture,
        blocks: Vec::new(),
        fault: None,
    };
    (live, tx)
}

fn block(n: usize, at: f64) -> Block {
    Block {
        samples: vec![0.0; n],
        at: wall(at),
    }
}

/// A live input's blocks taken while Find waits for its first sound are
/// all still in what it heard, so it is never placed late; a lost,
/// glitched or failed input counts as started and is told by what it
/// heard (Vernon 305 on #3181).
#[test]
fn a_live_input_keeps_every_block_and_tells_its_fault() {
    let (mut l, tx) = live("blocks");
    assert!(!l.started(), "started with nothing heard");
    tx.send(Event::Audio(block(480, T0))).unwrap();
    assert!(l.started());
    tx.send(Event::Audio(block(480, T0 + 0.01))).unwrap();
    assert!(l.started());
    tx.send(Event::Audio(block(240, T0 + 0.015))).unwrap();
    let s = Box::new(l).heard().unwrap();
    assert_eq!(s.sample_rate, FS);
    let lens: Vec<usize> = s.blocks.iter().map(|b| b.samples.len()).collect();
    assert_eq!(lens, [480, 480, 240]);
    assert_eq!(s.blocks[0].at, wall(T0));

    for (tag, e, why) in [
        ("lost", Event::Lost(480), "it lost 480 frames of sound"),
        ("glitch", Event::Glitch, "its sound glitched"),
        (
            "error",
            Event::Error("the device went away".into()),
            "the device went away",
        ),
    ] {
        let (mut l, tx) = live(tag);
        tx.send(e).unwrap();
        assert!(l.started(), "{tag}: not started");
        // Sound or another fault after it doesn't change what is told.
        tx.send(Event::Audio(block(480, T0))).unwrap();
        tx.send(Event::Lost(7)).unwrap();
        assert_eq!(
            Box::new(l).heard().map(|_| ()),
            Err(why.to_string()),
            "{tag}"
        );
    }
    // A fault after the first sound is told too.
    let (mut l, tx) = live("late-fault");
    tx.send(Event::Audio(block(480, T0))).unwrap();
    assert!(l.started());
    tx.send(Event::Lost(96)).unwrap();
    assert_eq!(
        Box::new(l).heard().map(|_| ()),
        Err("it lost 96 frames of sound".into())
    );
}
