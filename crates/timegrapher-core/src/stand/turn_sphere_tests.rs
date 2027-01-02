//! The whole-sphere Positions Test's route (#3064) on a simulated stand:
//! what its limits refuse before anything moves, how it turns, and a stop
//! in each part of it.

use super::*;
use crate::sphere::figures::Reading as Rate;
use crate::sphere::{SPHERE_26, SPHERE_50};

/// A stream that sets `stop` at the next turn of a servo once `armed`: a
/// STOP pressed while the stand turns.
struct StopWhenArmed {
    inner: Watched,
    at: Option<[Option<u16>; 2]>,
    armed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl ByteStream for StopWhenArmed {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.inner.write_all(bytes)?;
        let now = [TILT, ROTATION].map(|id| self.inner.bus.bus().position(id));
        let turned = self.at.replace(now).is_some_and(|before| before != now);
        if turned && self.armed.swap(false, Ordering::Relaxed) {
            self.stop.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.inner.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.inner.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.inner.set_reply_wait(wait)
    }
}

/// A stand with the reference limits going through the 26, a STOP pressed
/// during a turn in each part of the test.
struct Run {
    t: Turner,
    w: Watched,
    stand: Stand,
    armed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    stops: Vec<Stop>,
    measured: Vec<Rate>,
}

impl Run {
    fn new() -> Run {
        let w = Watched::new();
        let (armed, stop) = (Arc::<AtomicBool>::default(), Arc::<AtomicBool>::default());
        let mut c = Controller::new(Box::new(StopWhenArmed {
            inner: w.clone(),
            at: None,
            armed: Arc::clone(&armed),
            stop: Arc::clone(&stop),
        }));
        let [low, high] = ROTATION_LIMITS_DEG;
        let [away, toward] = TILT_LIMITS_DEG;
        let rotation = axis(Role::Rotation, Direction::Forward, low, high);
        let tilt = axis(Role::Tilt, Direction::Forward, away, toward);
        let rotation = c.centre_seam(ROTATION, &rotation).unwrap();
        let tilt = c.centre_seam(TILT, &tilt).unwrap();
        c.stop_on(Some(Arc::clone(&stop)));
        let stand = Stand::new(rotation, tilt).unwrap();
        w.turned();
        Run {
            t: Turner::new(Bench::bare(c), stand, TILT, ROTATION),
            w,
            stand,
            armed,
            stop,
            stops: SPHERE_26.stops(),
            measured: Vec::new(),
        }
    }

    /// Turn to each of `order`, at the angles the list gives, rotating
    /// only with the tilt level; measure there when `listening`.
    fn go(&mut self, order: &[usize], listening: bool) {
        for &position in order {
            let stop = &self.stops[position];
            let at = self.t.turn_to_stop(stop).unwrap().angles;
            let to = target(&self.stand, stop).unwrap();
            // A servo within 1° of its goal isn't driven.
            assert!(
                (at.rotation_deg - to.rotation_deg).abs() <= READBACK_DEG
                    && (at.tilt_deg - to.tilt_deg).abs() <= READBACK_DEG,
                "{stop:?} at {at:?}"
            );
            for (servo, other) in self.w.turned() {
                if servo == ROTATION {
                    let tilt = inside(self.stand.axis(Role::Tilt), other).unwrap();
                    assert!(tilt.abs() <= REST_DEG, "{tilt} into {stop:?}");
                }
            }
            if listening {
                self.t.begin_reading().unwrap();
                assert!(!self.t.end_reading().unwrap().flagged());
                self.measured.push(Rate {
                    position,
                    at_s: 91.0 * self.measured.len() as f64,
                    rate_s_per_day: 5.0,
                });
            }
        }
    }

    /// STOP while the stand turns to `position`: it stops there and then,
    /// both torques off, nothing can be measured and nothing more moves;
    /// what was measured still gives figures. Released, it can turn again.
    fn stopped_on_the_way_to(&mut self, position: usize) {
        let read = SPHERE_26.figures(&self.measured).positions;
        self.armed.store(true, Ordering::Relaxed);
        let stop = self.stops[position].clone();
        let e = self.t.turn_to_stop(&stop).unwrap_err();
        assert!(
            matches!(e, TurnError::Control(ControlError::Stopped { .. })),
            "{e:?}"
        );
        let at = || [TILT, ROTATION].map(|id| self.w.bus.bus().position(id));
        let stopped_at = at();
        for id in [TILT, ROTATION] {
            assert_eq!(self.w.bus.bus().torque_on(id), Some(false));
        }
        assert!(matches!(self.t.begin_reading(), Err(TurnError::NoReading)));
        assert!(self.t.turn_to_stop(&stop).is_err());
        assert_eq!(at(), stopped_at);
        let mut seen: Vec<usize> = self.measured.iter().map(|r| r.position).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(read.iter().flatten().count(), seen.len());
        self.stop.store(false, Ordering::Relaxed);
        self.w.turned();
    }
}

/// The whole move-through of the 26, then the start of each round and the
/// third visits, a STOP in each. Skip is a stop in the move-through and
/// then the rounds.
#[test]
fn a_sphere_test_turns_as_a_stand_may_and_stops_in_any_part() {
    let mut run = Run::new();
    let through = SPHERE_26.move_through();
    run.go(&through, false);
    assert!(run.measured.is_empty());
    run.stopped_on_the_way_to(through[0]);

    let rounds = SPHERE_26.two_rounds();
    for part in [&rounds[..26], &rounds[26..]] {
        run.go(&part[..3], true);
        run.stopped_on_the_way_to(part[3]);
    }
    // Most positions have fewer than two readings, so they go again.
    let third = SPHERE_26.third_round(&run.measured);
    run.go(&third[..2], true);
    run.stopped_on_the_way_to(third[2]);
    assert_eq!(run.measured.len(), 8);
}

/// A stand set up with these limits, in the stands' settings.
fn kept(rotation: [f64; 2], tilt: [f64; 2]) -> (StandStore, StandId) {
    let key = ControllerKey::Sim(1);
    let mut kept = StandSettings::new(key.clone(), ROTATION, TILT);
    for (servo, limits) in [(&mut kept.rotation, rotation), (&mut kept.tilt, tilt)] {
        servo.direction = Some(Direction::Forward);
        // The seam half a turn from the middle of the limits.
        let middle = (limits[0] + limits[1]) / 2.0 / COUNT_DEG;
        servo.zero = Some((f64::from(MID_POSITION) - middle).rem_euclid(4096.0) as u16);
        servo.limits_deg = Some(limits);
    }
    let mut store = StandStore::default();
    store.set(kept);
    (store, StandId::new(key, TILT, ROTATION))
}

/// Before anything moves, a stand that can't hold the watch in every
/// position says which it misses first, the servo, the angle and the limit,
/// in the user's position names; one that could only past 200° from 6 Down
/// counts as missing it.
#[test]
fn a_stand_that_cant_reach_the_sphere_says_what_it_misses() {
    let why = |rotation, tilt, names| {
        let (store, id) = kept(rotation, tilt);
        reaches_in(&store, None, &id, &SPHERE_50.stops_in(names), names).err()
    };
    use PositionNames::{HourDown, HourUp};
    assert_eq!(why(ROTATION_LIMITS_DEG, TILT_LIMITS_DEG, HourDown), None);
    for (rotation, tilt, names, words) in [
        (
            [-140.0, 186.0],
            TILT_LIMITS_DEG,
            HourDown,
            "rotation servo can't reach 11 Down, dial 3° up: it needs −148.5°, and its limits \
             stop at −140°",
        ),
        (
            [-140.0, 186.0],
            TILT_LIMITS_DEG,
            HourUp,
            "rotation servo can't reach 5 Up, dial 3° up: it needs −148.5°, and its limits stop \
             at −140°",
        ),
        (
            [-163.0, 170.0],
            TILT_LIMITS_DEG,
            HourDown,
            "rotation servo can't reach 12 Down: it needs +180°, and its limits stop at +170°",
        ),
        (
            ROTATION_LIMITS_DEG,
            [-80.0, 95.0],
            HourDown,
            "tilt servo can't reach 6 Down, dial 31° down: it needs −84.2°, and its limits stop \
             at −80°",
        ),
        (
            [-163.0, 170.0],
            TILT_LIMITS_DEG,
            HourUp,
            "rotation servo can't reach 6H: it needs +180°, and its limits stop at +170°",
        ),
    ] {
        let said = why(rotation, tilt, names);
        assert_eq!(said, Some(format!("the stand's {words}")));
    }
    // Inside the limits, but too far round: −148.5° is +211.5° with the
    // second, say.
    for (rotation, names, words) in [
        (
            [-10.0, 340.0],
            HourDown,
            "+281.9° for 8:30 Down, dial 55° up",
        ),
        ([-130.0, 220.0], HourDown, "+211.5° for 11 Down, dial 3° up"),
        ([-215.0, 135.0], HourUp, "−210° for 6:30 Up, dial 29° down"),
    ] {
        let six = ["6 Down", "12H"][usize::from(names == HourUp)];
        let said = why(rotation, TILT_LIMITS_DEG, names);
        let want = format!(
            "the stand would turn to {words}, and this test goes no further than 200° from \
             {six}: run Set Up again"
        );
        assert_eq!(said, Some(want));
    }
    // Settings that can't be read are no stand never set up.
    let (store, id) = kept(ROTATION_LIMITS_DEG, TILT_LIMITS_DEG);
    let unreadable = Some("no key".to_string());
    let said = reaches_in(&store, unreadable, &id, &SPHERE_50.stops(), HourDown);
    assert_eq!(
        said,
        Err("the stands' settings can't be read: no key".into())
    );
}

/// A stand never set up is refused before any position is looked at.
#[test]
fn a_stand_not_set_up_cant_reach_the_sphere() {
    let id = StandId::new(ControllerKey::Sim(9064), TILT, ROTATION);
    let asked = Turner::reaches(&id, &SPHERE_26.stops(), PositionNames::HourDown);
    assert_eq!(asked, Err(NOT_SET_UP.into()));
}
