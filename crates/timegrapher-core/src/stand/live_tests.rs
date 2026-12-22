//! What a turn tells the Stand pane as it moves (#3510), on simulated
//! servos that take their time: both servos change before the turn ends,
//! and a resting servo that never answers costs the turn nothing.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::*;
use crate::stand::bench::{sim_bench, sim_bus};
use crate::stand::controller::{ControlError, ARRIVAL_POLL};
use crate::stand::feetech::sim::Fault;
use crate::stand::feetech::{register, ByteStream};
use crate::stand::port::{SharedSim, REPLY_TIMEOUT, SIM_ROTATION_ID, SIM_TILT_ID};
use crate::stand::setup::Pose;
use crate::stand::turn::{TurnError, Turner};
use crate::stop::Stop;

/// What a [`Probe`] saw, in order.
#[derive(Default)]
struct Seen {
    /// Each block read of what a servo reads now while one of them moves:
    /// its bus ID, and whether that is the one moving.
    checks: Vec<(u8, bool)>,
    /// The Details told at each of those.
    told: Vec<Details>,
}

/// A paced bus that looks at every packet: what the turn's checks read,
/// what [`Live`] had been told by then, and makes things go wrong.
struct Probe {
    bus: SharedSim,
    live: Live,
    seen: Arc<Mutex<Seen>>,
    /// The resting servo never answers during a move.
    resting_silent: bool,
    /// Press Stop at the check of the resting servo numbered this.
    stop_at: Option<usize>,
    stop: Arc<AtomicBool>,
}

impl ByteStream for Probe {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let id = bytes[2];
        let moving = [SIM_TILT_ID, SIM_ROTATION_ID]
            .into_iter()
            .find(|id| self.bus.bus().torque_on(*id) == Some(true));
        let block = bytes[4] == 0x02 && bytes[5..7] == [register::PRESENT_POSITION, 15];
        if let (Some(moving), true) = (moving, block) {
            let mut seen = self.seen.lock().unwrap();
            seen.checks.push((id, id == moving));
            seen.told.extend(self.live.last().map(|(_, d)| d));
            if id != moving {
                let resting = seen.checks.iter().filter(|c| !c.1).count();
                if self.stop_at == Some(resting) {
                    self.stop.store(true, Ordering::Relaxed);
                }
                // A warmer servo at each check, so a read that shows the
                // resting one is told from one that doesn't.
                let warm = [u8::try_from(30 + resting % 20).unwrap()];
                let mut bus = self.bus.bus();
                bus.set_registers(id, register::PRESENT_TEMPERATURE, &warm);
                if self.resting_silent {
                    bus.queue_fault(Fault::Drop);
                }
            }
        }
        self.bus.write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.bus.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.bus.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.bus.set_reply_wait(wait)
    }
}

struct Rig {
    turner: Turner,
    bus: SharedSim,
    live: Live,
    seen: Arc<Mutex<Seen>>,
}

/// The simulated stand at rotation −90°, tilt 0°, opened to turn.
fn rig(resting_silent: bool, stop_at: Option<usize>) -> Rig {
    let bus = SharedSim::new(sim_bus().paced());
    let (live, seen) = (Live::default(), Arc::default());
    let stop = Arc::new(AtomicBool::new(false));
    let probe = Probe {
        bus: bus.clone(),
        live: live.clone(),
        seen: Arc::clone(&seen),
        resting_silent,
        stop_at,
        stop: Arc::clone(&stop),
    };
    let (mut bench, stand) = sim_bench(Box::new(probe));
    bench.controller().stop_on(Some(stop));
    Rig {
        turner: Turner::new(bench, stand, SIM_TILT_ID, SIM_ROTATION_ID),
        bus,
        live,
        seen,
    }
}

/// Ten degrees of rotation, then ten of tilt.
fn both_turn() -> Stop {
    Stop::Typed {
        name: "Ten".into(),
        tilt_deg: 10.0,
        rotation_deg: -80.0,
    }
}

fn row(d: &Details, id: u8) -> crate::stand::bench::ServoRow {
    let mut d = d.clone();
    d.servo_mut(id).expect("both servos").clone()
}

/// Each value named `what` told of servo `id`, repeats dropped.
fn told(seen: &Seen, id: u8, what: &str) -> Vec<String> {
    let mut all: Vec<String> = (seen.told.iter())
        .map(|d| {
            let facts = row(d, id).facts();
            let of = facts.into_iter().find(|f| f.0 == what);
            of.unwrap_or_else(|| panic!("{what}")).1
        })
        .collect();
    all.dedup();
    all
}

/// Before the turn ends, each servo's angle is told at every step on its
/// way, moving with its torque on and its speed read; the resting servo's
/// values go on changing meanwhile, its torque off.
#[test]
fn both_servos_are_told_at_each_check_before_the_turn_ends() {
    let mut r = rig(false, None);
    r.turner.tell(r.live.clone());
    r.turner.turn_to_stop(&both_turn()).unwrap();
    let seen = r.seen.lock().unwrap();
    let mut poses: Vec<Pose> = seen.told.iter().filter_map(Details::pose).collect();
    poses.dedup();
    let first = poses[0];
    assert_eq!((first.rotation_deg, first.tilt_deg), (-90.0, 0.0));
    let between = |lo: f64, x: f64, hi: f64| lo < x && x < hi;
    let on_the_way =
        |f: fn(&Pose) -> f64, lo, hi| poses.iter().filter(|p| between(lo, f(p), hi)).count();
    // 114 counts at 7 a check: 16 steps of each servo.
    assert!(on_the_way(|p| p.rotation_deg, -89.9, -80.1) >= 14);
    assert!(on_the_way(|p| p.tilt_deg, 0.1, 9.9) >= 14);
    for id in [SIM_ROTATION_ID, SIM_TILT_ID] {
        let warm = told(&seen, id, "Temperature").len();
        assert!(warm > 10, "read as it rests: {warm} on {id}");
        assert!(told(&seen, id, "Speed").len() > 1);
    }
    let last = seen.told.last().unwrap();
    let torque = |id| (row(last, id).facts().into_iter()).find(|f| f.0 == "Torque");
    assert_eq!(torque(SIM_TILT_ID), Some(("Torque", "on".into())));
    let limp = Some(("Torque", "off".into()));
    assert_eq!(torque(SIM_ROTATION_ID), limp);
}

/// Every reply of the resting servo lost: the turn arrives, asks for none
/// of them again, waits for each no longer than a check, and checks the
/// moving servo as often as when none is lost.
#[test]
fn a_resting_servo_that_never_answers_costs_the_turn_nothing() {
    let checks = |silent: bool| {
        let mut r = rig(silent, None);
        r.turner.tell(r.live.clone());
        r.turner.turn_to_stop(&both_turn()).unwrap();
        let checks = std::mem::take(&mut r.seen.lock().unwrap().checks);
        let waited = r.bus.bus().waited();
        (checks, waited)
    };
    let (answered, none) = checks(false);
    let (silent, waited) = checks(true);
    assert_eq!(silent, answered, "the same requests, none twice");
    assert_eq!(none, Duration::ZERO);
    let lost = silent.iter().filter(|c| !c.1).count();
    assert!(lost > 20, "{lost}");
    assert_eq!(waited, ARRIVAL_POLL * u32::try_from(lost).unwrap());
    assert!(ARRIVAL_POLL < REPLY_TIMEOUT);
}

/// The E-STOP as the resting servo doesn't answer: the moving one isn't
/// checked again before the turn stops, both torques off, short of where
/// it was going.
#[test]
fn a_silent_resting_servo_doesnt_hold_up_the_e_stop() {
    let mut r = rig(true, Some(5));
    r.turner.tell(r.live.clone());
    let e = r.turner.turn_to_stop(&both_turn()).unwrap_err();
    let id = SIM_ROTATION_ID;
    assert!(
        matches!(e, TurnError::Control(ControlError::Stopped { id: at }) if at == id),
        "{e:?}"
    );
    let seen = r.seen.lock().unwrap();
    let from = seen.checks.iter().filter(|c| !c.1).count();
    assert_eq!(from, 5, "no more after the stop: {:?}", seen.checks);
    // The check it was pressed at is the fifth; one more finds it pressed.
    assert_eq!(seen.checks.iter().filter(|c| c.1).count(), 6);
    let bus = r.bus.bus();
    assert_eq!(bus.torque_on(id), Some(false));
    assert_eq!(bus.torque_on(SIM_TILT_ID), Some(false));
    // Six steps of the 16.
    assert_eq!(bus.position(id), Some(1024 + 6 * 7));
}

/// A turn nobody watches (the command line) reads only the servo that
/// moves; and Set Up moving a stand forgets where its last turn left it.
#[test]
fn only_a_watched_turn_reads_the_resting_servo() {
    let mut r = rig(false, None);
    r.turner.turn_to_stop(&both_turn()).unwrap();
    assert!(r.seen.lock().unwrap().checks.iter().all(|c| c.1));
    assert_eq!(r.live.last(), None);
    r.turner.tell(r.live.clone());
    let back = Stop::Typed {
        name: "Back".into(),
        tilt_deg: 9.0,
        rotation_deg: -80.0,
    };
    r.turner.turn_to_stop(&back).unwrap();
    assert!(r.live.last().is_some());
    r.live.clear();
    assert_eq!(r.live.last(), None);
}
