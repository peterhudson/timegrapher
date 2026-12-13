//! Set Up's Check, Limits and Copy From Another Stand steps, and the
//! outside-limits check, on a simulated controller (S7b).

use std::fs;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::*;
use crate::session::Position;
use crate::stand::controller::Controller;
use crate::stand::feetech::sim::{SimBus, SimServo};
use crate::stand::feetech::ByteStream;
use crate::stand::geometry::{counts_of, Direction, Reading};
use crate::stand::port::{ControllerInfo, ControllerKey, SharedSim};
use crate::stand::store;

const LOW: u8 = 1;
const HIGH: u8 = 2;

/// The prototype's roles: the rotation servo on bus ID 2.
const PROTOTYPE: Roles = Roles {
    rotation: HIGH,
    tilt: LOW,
};

fn key() -> ControllerKey {
    ControllerKey::Sim(1)
}

fn id() -> StandId {
    StandId::new(key(), LOW, HIGH)
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-check-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d.join(store::STORE_FILE)
}

/// A Set Up of a simulated stand, servos on bus IDs 1 (tilt) and 2
/// (rotation) at `counts`, keeping its settings in `store`.
fn set_up(counts: [u16; 2], store: &std::path::Path) -> (SharedSim, SetUp) {
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, counts[0]),
        SimServo::new(HIGH, counts[1]),
    ]));
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let bench = Bench::over(info, Controller::new(Box::new(bus.clone())), store);
    (bus, SetUp::on(bench, id(), store.to_path_buf()))
}

/// The reference stand's reach (#3099, the owner's measurement): about
/// 340° each way from 6D before the tilt cable is taut.
const REACH: [f64; 2] = [340.0, 340.0];

/// Keep [`REACH`] for the stand, as Set Up's Reach step records it, so free
/// jogs and limits may go past Check's move (Norm 192 on #3099).
fn reach_kept(store: &std::path::Path) {
    StandStore::update_at(store, |st| {
        for s in &mut st.stands {
            s.reach_deg = Some(REACH);
        }
        Ok(())
    })
    .unwrap();
}

/// [`set_up`], with the roles kept and the stand matched where it is.
fn matched(counts: [u16; 2], store: &std::path::Path) -> (SharedSim, SetUp) {
    let (bus, mut s) = set_up(counts, store);
    s.keep_roles(PROTOTYPE).unwrap();
    reach_kept(store);
    s.matched().unwrap();
    (bus, s)
}

fn position(bus: &SharedSim, id: u8) -> u16 {
    bus.bus().position(id).expect("servo on the bus")
}

fn torque_off(bus: &SharedSim) -> bool {
    let b = bus.bus();
    [LOW, HIGH].iter().all(|&i| b.torque_on(i) == Some(false))
}

fn kept(store: &std::path::Path) -> StandSettings {
    StandStore::load_from(store).unwrap().stands[0].clone()
}

/// 45°, in counts.
fn check_counts() -> u16 {
    counts_of(CHECK_DEG).round() as u16
}

/// Room for the stand's limits: rotation −135° to +180° (the eight poise
/// stops), tilt ±95°.
const ROOMY: StandLimits = StandLimits {
    rotation: [-135.0, 180.0],
    tilt: [-95.0, 95.0],
};

#[test]
fn check_turns_each_servo_45_degrees_from_rest_and_back() {
    let p = scratch("check");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.check(Role::Rotation).unwrap();
    assert_eq!(position(&bus, HIGH), 2048 + check_counts(), "45° clockwise");
    assert_eq!(position(&bus, LOW), 2048, "only the rotation moved");
    assert!(torque_off(&bus));
    s.seen(Role::Rotation, Seen::Yes).unwrap();
    assert_eq!(position(&bus, HIGH), 2048, "back at rest");
    s.check(Role::Tilt).unwrap();
    assert_eq!(position(&bus, LOW), 2048 + check_counts());
    s.seen(Role::Tilt, Seen::Yes).unwrap();
    assert_eq!(position(&bus, LOW), 2048);
    let k = kept(&p);
    assert_eq!(k.rotation.direction, Some(Direction::Forward));
    assert_eq!(k.tilt.direction, Some(Direction::Forward));
}

#[test]
fn check_waits_for_match() {
    let p = scratch("check-first");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    assert!(s.check(Role::Rotation).is_err(), "Match first");
    assert_eq!(position(&bus, HIGH), 2048);
    assert!(s.angles().is_none());
}

#[test]
fn the_other_way_flips_the_direction_and_the_move_repeats_the_other_way() {
    let p = scratch("flip");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.check(Role::Tilt).unwrap();
    s.seen(Role::Tilt, Seen::OtherWay).unwrap();
    assert_eq!(position(&bus, LOW), 2048, "back at rest first");
    assert_eq!(kept(&p).tilt.direction, Some(Direction::Reversed));
    assert_eq!(kept(&p).tilt.zero, Some(2048), "the zero stays");
    s.check(Role::Tilt).unwrap();
    assert_eq!(
        position(&bus, LOW),
        2048 - check_counts(),
        "now down its counts"
    );
    assert_eq!(s.angles().map(|a| a[1].round()), Some(45.0));
    s.seen(Role::Tilt, Seen::Yes).unwrap();
    assert_eq!(kept(&p).tilt.direction, Some(Direction::Reversed));
}

#[test]
fn something_else_goes_back_to_rest_and_changes_nothing() {
    let p = scratch("else");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.check(Role::Rotation).unwrap();
    s.seen(Role::Rotation, Seen::SomethingElse).unwrap();
    assert_eq!(position(&bus, HIGH), 2048);
    assert_eq!(kept(&p).rotation.direction, Some(Direction::Forward));
    assert!(torque_off(&bus));
}

#[test]
fn a_free_jog_past_the_seam_recentres_and_keeps_the_angle() {
    let p = scratch("past-seam");
    // The rotation servo rests 196 counts short of the seam.
    let (bus, mut s) = matched([2048, 3900], &p);
    for _ in 0..3 {
        assert!(s.jog(Role::Rotation, 15.0).unwrap());
    }
    // The servo never passed 4095 to 0: it was recentred first.
    let now = position(&bus, HIGH);
    let zero = kept(&p).rotation.zero.unwrap();
    let from_zero = (i32::from(now) - i32::from(zero)).rem_euclid(4096);
    assert_eq!(from_zero, 3 * 171, "the zero moved with the recentring");
    let deg = s.angles().unwrap()[0];
    assert!((deg - 45.0).abs() < 0.2, "{deg}");
    assert!(torque_off(&bus));
}

#[test]
fn a_free_jog_reads_past_half_a_turn() {
    let p = scratch("past-half");
    let (_bus, mut s) = matched([2048, 2048], &p);
    for _ in 0..13 {
        s.jog(Role::Rotation, 15.0).unwrap();
    }
    let deg = s.angles().unwrap()[0];
    assert!((deg - 195.0).abs() < 0.5, "190° not −170°: {deg}");
    for _ in 0..26 {
        s.jog(Role::Rotation, -15.0).unwrap();
    }
    let deg = s.angles().unwrap()[0];
    assert!((deg + 195.0).abs() < 0.5, "{deg}");
}

#[test]
fn a_free_jog_ignores_old_limits_and_stops_where_no_reach_is_kept() {
    let p = scratch("free-reach");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    // Limits kept from an earlier Set Up, 2° above rest.
    StandStore::update_at(&p, |st| {
        st.stands[0].rotation.limits_deg = Some([-150.0, 2.0]);
        Ok(())
    })
    .unwrap();
    s.bench.reload(&p);
    s.matched().unwrap();
    s.jog(Role::Rotation, 5.0).unwrap();
    assert_eq!(position(&bus, HIGH), 2048 + 57, "past the old limit");
    while s.jog(Role::Rotation, 15.0).unwrap() {}
    let deg = s.angles().unwrap()[0];
    // No reach recorded yet: Check's move and one jog step (Norm 192 on
    // #3099, section 2), where FREE_REACH_DEG let it run on to 350°.
    assert!((deg - UNREACHED_FREE_DEG).abs() < 0.1, "{deg}");
}

#[test]
fn finish_keeps_the_limits_centres_the_seams_and_comes_back_to_rest() {
    let p = scratch("finish");
    let (bus, mut s) = matched([2048, 300], &p);
    s.jog(Role::Rotation, 15.0).unwrap();
    s.jog(Role::Tilt, -15.0).unwrap();
    let missed = s.finish(ROOMY, PositionNames::Crown).unwrap();
    assert!(missed.is_empty(), "{missed:?}");
    let k = kept(&p);
    assert_eq!(k.rotation.limits_deg, Some(ROOMY.rotation));
    assert_eq!(k.tilt.limits_deg, Some(ROOMY.tilt));
    let stand = k.stand().expect("set up");
    for role in CHECKS {
        let axis = stand.axis(role);
        assert!(axis.seam_in_gap(), "{role:?}");
        let raw = position(&bus, PROTOTYPE.of(role));
        match axis.reading(raw) {
            Reading::Inside { deg } => assert!(deg.abs() < 0.1, "{role:?} at rest: {deg}"),
            r => panic!("{role:?} {r:?}"),
        }
    }
    assert_eq!(s.kept_limits(), Some(ROOMY));
    assert!(s.angles().is_none(), "jogs keep inside the limits again");
    assert!(torque_off(&bus));
}

/// Set Up opens again after the rotation's kept wind was lost. Both
/// servos are inside their limits, off the checked lines. The return
/// must pass the unknown wind through the bench and move neither servo.
fn return_with_wind_lost(tilt_zero: u16) {
    use crate::stand::feetech::register;
    use crate::stand::wind::NotKnownWhy;
    let p = scratch(&format!("return-wind-lost-{tilt_zero}"));
    let (bus, mut s) = matched([tilt_zero, 2048], &p);
    for _ in 0..4 {
        s.jog(Role::Rotation, 15.0).unwrap();
    }
    for _ in 0..2 {
        s.jog(Role::Tilt, 15.0).unwrap();
    }
    let before = [position(&bus, LOW), position(&bus, HIGH)];
    drop(s);
    StandStore::update_at(&p, |store| {
        store.stands[0].rotation.lose_wind(NotKnownWhy::LostRead);
        Ok(())
    })
    .unwrap();
    let (bus, mut s) = set_up(before, &p);
    assert!(!s.bench.wind_row(HIGH).unwrap().known());
    let sent = bus.bus().sent().len();
    let result = s.finish(ROOMY, PositionNames::HourDown);
    assert!(
        !bus.bus().sent()[sent..]
            .iter()
            .any(|p| p[4] == 0x03 && p[5] == register::GOAL_POSITION),
        "Finish sent a goal with the wind unknown: {result:?}"
    );
    assert_eq!(
        result.unwrap_err(),
        "The rotation cable wind isn't known\n\
         The stand won't turn itself back. Jog it back to 6 down."
    );
    assert_eq!(s.bench.range_refusal(), Some(("wind_not_known", None)));
    assert_eq!([position(&bus, LOW), position(&bus, HIGH)], before);
    assert!(torque_off(&bus));
}

#[test]
fn a_return_off_the_table_with_the_rotation_wind_lost_moves_nothing() {
    // The seams are already in their gaps. The first move is to level.
    return_with_wind_lost(2048);
}

#[test]
fn a_return_with_lost_wind_is_refused_before_centring() {
    // The tilt seam needs centring. This would itself move the tilt to
    // level and make the return appear to start on the table.
    return_with_wind_lost(300);
}

#[test]
fn finish_refuses_limits_it_cant_keep_and_keeps_nothing() {
    let p = scratch("bad-limits");
    let (_bus, mut s) = matched([2048, 2048], &p);
    let bad = StandLimits {
        tilt: [10.0, 5.0],
        ..ROOMY
    };
    let e = s.finish(bad, PositionNames::Crown).unwrap_err();
    assert_eq!(e, "Tilt: the clamp-away-from-you limit must be a smaller angle than the clamp-toward-you one.");
    let small_gap = StandLimits {
        rotation: [-180.0, 175.0],
        ..ROOMY
    };
    let e = s.finish(small_gap, PositionNames::Crown).unwrap_err();
    assert!(
        e.starts_with("Rotation: the limits leave 5° of the turn."),
        "{e}"
    );
    assert_eq!(kept(&p).rotation.limits_deg, None);
    // A servo standing outside limits typed now is refused too.
    s.jog(Role::Rotation, 15.0).unwrap();
    s.jog(Role::Rotation, 15.0).unwrap();
    let short = StandLimits {
        rotation: [-100.0, 20.0],
        ..ROOMY
    };
    assert!(s.finish(short, PositionNames::Crown).is_err());
    assert_eq!(kept(&p).rotation.limits_deg, None);
}

#[test]
fn the_reach_check_names_what_the_limits_miss() {
    let short = StandLimits {
        rotation: [-170.0, 170.0],
        tilt: [-95.0, 95.0],
    };
    // −150° and −157.5° are off the range: Set Up names them too (Norm
    // 200 on #3144, 7676648348 item 2).
    assert_eq!(
        reach(&short, PositionNames::HourDown).unwrap(),
        [
            "Rotation needs to reach 12D (+180°). Your limits stop at +170°.",
            "Rotation limits from −135° to +210° hold every built-in test.",
            "11 Down (Dynamic Poise, 12 stops) needs rotation +210°, but your limits put it at \
             −150°, outside the range the stand is checked to turn to. To run it, let the \
             rotation reach +210°.",
            "11:15 Down (Dynamic Poise, 16 stops) needs rotation +202.5°, but your limits put \
             it at −157.5°, outside the range the stand is checked to turn to. To run it, let \
             the rotation reach +202.5°."
        ]
    );
    let low_tilt = StandLimits {
        rotation: [-135.0, 180.0],
        tilt: [-30.0, 30.0],
    };
    let words = reach(&low_tilt, PositionNames::Crown).unwrap();
    assert_eq!(
        words,
        [
            "Tilt needs to reach DU (+90°). Your limits stop at +30°.",
            "Tilt needs to reach DD (−90°). Your limits stop at −30°."
        ]
    );
    assert!(reach(&ROOMY, PositionNames::Crown).unwrap().is_empty());
    // Limits that leave out rest are refused: Finish ends there.
    let no_rest = StandLimits {
        tilt: [10.0, 95.0],
        ..ROOMY
    };
    assert_eq!(
        reach(&no_rest, PositionNames::HourDown),
        Err("Tilt: the limits must include 6D (0°).".to_string())
    );
    assert_eq!(rest_name(PositionNames::Crown), "CR");
}

#[test]
fn angles_are_written_signed() {
    assert_eq!(angle_words(170.0), "+170°");
    assert_eq!(angle_words(-92.54), "−92.5°");
    assert_eq!(angle_words(0.0), "0°");
    assert_eq!(angle_words(-0.04), "0°");
}

/// A second stand, on controller `sim:2`, set up with its rotation servo
/// on bus ID 1, reversed, and its limits.
fn other_stand(store: &std::path::Path) -> StandId {
    let mut other = StandSettings::new(ControllerKey::Sim(2), LOW, HIGH);
    other.rotation.direction = Some(Direction::Reversed);
    other.rotation.zero = Some(1000);
    other.rotation.limits_deg = Some([-140.0, 185.0]);
    other.tilt.direction = Some(Direction::Forward);
    other.tilt.zero = Some(3000);
    other.tilt.limits_deg = Some([-90.0, 92.0]);
    let id = other.id();
    StandStore::update_at(store, |st| {
        st.set(other);
        Ok(())
    })
    .unwrap();
    id
}

#[test]
fn copy_from_another_stand_keeps_match_and_check() {
    let p = scratch("copy");
    let (bus, mut s) = set_up([2048, 2048], &p);
    let from = other_stand(&p);
    assert_eq!(s.copies(), vec![from.clone()]);
    let copied = s.copy_from(&from).unwrap();
    assert_eq!(
        copied.roles,
        Roles {
            rotation: LOW,
            tilt: HIGH
        },
        "lower bus ID for lower bus ID"
    );
    assert_eq!(copied.limits.rotation, [-140.0, 185.0]);
    assert_eq!(copied.limits.tilt, [-90.0, 92.0]);
    let ours = StandStore::load_from(&p)
        .unwrap()
        .get(&id())
        .unwrap()
        .clone();
    assert_eq!(ours.rotation.direction, Some(Direction::Reversed));
    assert_eq!(ours.tilt.direction, Some(Direction::Forward));
    // Match and Check still run: no zero, no limits kept yet.
    assert_eq!((ours.rotation.zero, ours.tilt.zero), (None, None));
    assert_eq!(
        (ours.rotation.limits_deg, ours.tilt.limits_deg),
        (None, None)
    );
    assert!(s.check(Role::Rotation).is_err(), "Match first");
    s.matched().unwrap();
    // Check turns the copied way: reversed, down its counts.
    s.check(Role::Rotation).unwrap();
    assert_eq!(position(&bus, LOW), 2048 - check_counts());
    s.seen(Role::Rotation, Seen::Yes).unwrap();
    reach_kept(&p);
    s.finish(copied.limits, PositionNames::Crown).unwrap();
    assert_eq!(s.kept_limits(), Some(copied.limits));
    assert!(s.copies().contains(&from));
}

#[test]
fn a_stand_not_set_up_is_not_offered_to_copy() {
    let p = scratch("copy-none");
    let (_bus, mut s) = set_up([2048, 2048], &p);
    let mut half = StandSettings::new(ControllerKey::Sim(2), LOW, HIGH);
    half.rotation.direction = Some(Direction::Forward);
    let half_id = half.id();
    StandStore::update_at(&p, |st| {
        st.set(half);
        Ok(())
    })
    .unwrap();
    assert!(s.copies().is_empty());
    assert!(s.copy_from(&half_id).is_err());
    assert!(s.kept_roles().is_none(), "nothing kept");
}

#[test]
fn roles_swapped_forget_direction_and_limits_but_keep_the_zero() {
    let p = scratch("swap-clears");
    let (_bus, mut s) = matched([2048, 2048], &p);
    s.finish(ROOMY, PositionNames::Crown).unwrap();
    let before = kept(&p);
    s.keep_roles(Roles {
        rotation: LOW,
        tilt: HIGH,
    })
    .unwrap();
    let k = kept(&p);
    assert_eq!(k.rotation.bus_id, LOW);
    assert_eq!((k.rotation.direction, k.rotation.limits_deg), (None, None));
    assert_eq!((k.tilt.direction, k.tilt.limits_deg), (None, None));
    assert_eq!(
        k.rotation.zero, before.tilt.zero,
        "the zero stays with its servo"
    );
    // The same roles again keep everything.
    s.keep_roles(Roles {
        rotation: LOW,
        tilt: HIGH,
    })
    .unwrap();
    assert_eq!(kept(&p).rotation.zero, before.tilt.zero);
}

#[test]
fn a_stand_outside_its_limits_is_asked_back() {
    let p = scratch("outside");
    let (bus, mut s) = matched([2048, 2048], &p);
    let limits = StandLimits {
        rotation: [-90.0, 90.0],
        tilt: [-95.0, 95.0],
    };
    s.finish(limits, PositionNames::Crown).unwrap();
    assert_eq!(s.outside("Stand B").unwrap(), None, "at rest, inside");
    // Turned by hand while off, to −120°: 30° short of its low limit, so
    // back up the angles, the + way.
    let at = |deg: f64, zero: u16| {
        (i32::from(zero) + counts_of(deg).round() as i32).rem_euclid(4096) as u16
    };
    let zero = kept(&p).rotation.zero.unwrap();
    assert!(bus.bus().turn_by_hand(HIGH, at(-120.0, zero)));
    assert_eq!(
        s.outside("Stand B").unwrap().as_deref(),
        Some(
            "Stand B is outside its limits, probably turned by hand while off. Press Clockwise \
             to bring the rotation back between them."
        )
    );
    // A jog the way it names, from the gap, stops at the first limit:
    // inside again.
    s.jog(Role::Rotation, 15.0).unwrap();
    for _ in 0..10 {
        if s.outside("Stand B").unwrap().is_none() {
            break;
        }
        s.jog(Role::Rotation, 15.0).unwrap();
    }
    assert_eq!(s.outside("Stand B").unwrap(), None);
    // The tilt 25° past its high limit: back down, the − way.
    let zero = kept(&p).tilt.zero.unwrap();
    assert!(bus.bus().turn_by_hand(LOW, at(120.0, zero)));
    assert_eq!(
        s.outside("Stand B").unwrap().as_deref(),
        Some(
            "Stand B is outside its limits, probably turned by hand while off. Press Clamp Away From \
             You to bring the tilt back between them."
        )
    );
}

#[test]
fn a_recentred_servo_keeps_its_taught_counts_where_they_were() {
    let mut s = StandSettings::new(key(), HIGH, LOW);
    s.rotation.zero = Some(4000);
    s.teach(Position::H3, [-1000, 90]);
    s.shift(HIGH, 200);
    assert_eq!(s.rotation.zero, Some(104));
    // Counted from the zero, which moved with the counts (Norm 192).
    assert_eq!(s.taught[0].at(), [-1000, 90]);
    s.shift(9, 50);
    assert_eq!(s.rotation.zero, Some(104), "another servo changes nothing");
}

#[test]
fn the_check_poses_turn_one_servo_45_degrees_from_rest() {
    assert_eq!(
        check_pose(Role::Rotation),
        Pose {
            tilt_deg: 0.0,
            rotation_deg: 45.0
        }
    );
    assert_eq!(
        check_pose(Role::Tilt),
        Pose {
            tilt_deg: 45.0,
            rotation_deg: 0.0
        }
    );
}

/// A bus that answers until `left` more packets have been sent, then
/// never again: a servo that stops answering part way through.
struct Failing {
    bus: SharedSim,
    left: Arc<AtomicUsize>,
}

impl ByteStream for Failing {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let left = self.left.load(Ordering::Relaxed);
        if left == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.left.store(left - 1, Ordering::Relaxed);
        self.bus.write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        match self.left.load(Ordering::Relaxed) {
            0 => Err(io::ErrorKind::TimedOut.into()),
            _ => self.bus.read_exact(buf),
        }
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.bus.clear_input()
    }
}

/// [`matched`] over a bus that fails once `left` runs out: `usize::MAX`
/// until the test sets it.
fn failing_matched(
    counts: [u16; 2],
    store: &std::path::Path,
) -> (SharedSim, Arc<AtomicUsize>, SetUp) {
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, counts[0]),
        SimServo::new(HIGH, counts[1]),
    ]));
    let left = Arc::new(AtomicUsize::new(usize::MAX));
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let stream = Failing {
        bus: bus.clone(),
        left: left.clone(),
    };
    let bench = Bench::over(info, Controller::new(Box::new(stream)), store);
    let mut s = SetUp::on(bench, id(), store.to_path_buf());
    s.keep_roles(PROTOTYPE).unwrap();
    reach_kept(store);
    s.matched().unwrap();
    (bus, left, s)
}

/// The shaft count the kept rotation zero names: the zero plus the
/// servo's reading offset.
fn zero_shaft(bus: &SharedSim, store: &std::path::Path) -> u16 {
    let zero = kept(store).rotation.zero.unwrap();
    let offset = bus.bus().offset(HIGH).unwrap();
    (zero + offset) % 4096
}

#[test]
fn a_finish_that_fails_part_way_keeps_the_zero_true_to_the_servo() {
    // The rotation's seam lies inside its limits until Finish centres it,
    // which recentres it twice; the servo stops answering after each
    // packet in turn (Felix 38).
    let (mut failed, mut forgotten) = (0, 0);
    for after in 0..80 {
        let p = scratch(&format!("fails-{after}"));
        let (bus, left, mut s) = failing_matched([2048, 300], &p);
        let before = zero_shaft(&bus, &p);
        left.store(after, Ordering::Relaxed);
        if s.finish(ROOMY, PositionNames::Crown).is_err() {
            failed += 1;
        }
        // Either the zero still names the same shaft count, or it is
        // forgotten, with the limits, and the stand must be matched again.
        if kept(&p).rotation.zero.is_some() {
            assert_eq!(
                zero_shaft(&bus, &p),
                before,
                "failing after {after} packets"
            );
        } else {
            forgotten += 1;
            assert_eq!(kept(&p).rotation.limits_deg, None);
        }
    }
    assert!(failed > 40, "most of the runs fail part way: {failed}");
    assert!(
        forgotten > 0 && forgotten < failed,
        "{forgotten} of {failed}"
    );
}

/// How far `now`, an angle of the rotation from rest, lies from what the
/// servo reads from its kept zero, over a whole turn.
fn off_reading(now: f64, bus: &SharedSim, store: &std::path::Path) -> f64 {
    let zero = i32::from(kept(store).rotation.zero.unwrap());
    let raw = i32::from(position(bus, HIGH));
    let read = f64::from(raw - zero) * 360.0 / 4096.0;
    ((now - read) + 180.0).rem_euclid(360.0) - 180.0
}

#[test]
fn the_angle_from_rest_follows_the_servo_as_it_settles() {
    // Each jog, the servo settles 2 counts on once its torque is off
    // (Norm 173): the angle is read, not summed from what was asked.
    let p = scratch("settles");
    let (bus, mut s) = matched([2048, 2048], &p);
    for _ in 0..12 {
        s.jog(Role::Rotation, 15.0).unwrap();
        let settled = position(&bus, HIGH) + 2;
        assert!(bus.bus().turn_by_hand(HIGH, settled));
    }
    // The next jog reads where it settled before it moves on.
    s.jog(Role::Rotation, 0.1).unwrap();
    let now = s.angles().unwrap()[0];
    let off = off_reading(now, &bus, &p);
    assert!(off.abs() < 0.1, "Now {now} is {off}° off the servo");
    assert!(now > 182.0, "past half a turn, settles counted: {now}");
    // Set Here, then Finish: the limit holds where the servo is.
    let here = StandLimits {
        rotation: [-135.0, now],
        ..ROOMY
    };
    s.finish(here, PositionNames::Crown).unwrap();
    assert_eq!(kept(&p).rotation.limits_deg, Some([-135.0, now]));
}

#[test]
fn a_step_that_ends_at_the_seam_and_reads_across_it_counts_one_more() {
    // The rotation 171 counts short of 4095: a 15° step ends on it, and
    // the servo settles over the seam to read 0 (Norm 173).
    let p = scratch("seam-end");
    let (bus, mut s) = matched([2048, 4095 - 171], &p);
    s.jog(Role::Rotation, 15.0).unwrap();
    assert_eq!(position(&bus, HIGH), 4095);
    assert!(bus.bus().turn_by_hand(HIGH, 0));
    s.jog(Role::Rotation, 15.0).unwrap();
    let now = s.angles().unwrap()[0];
    let off = off_reading(now, &bus, &p);
    assert!(off.abs() < 0.1, "Now {now} is {off}° off the servo");
    assert!((now - 30.0).abs() < 0.5, "two steps on, not a turn: {now}");
}

#[test]
fn from_outside_its_limits_only_the_way_back_jogs() {
    let p = scratch("way-back");
    let (bus, mut s) = matched([2048, 2048], &p);
    let limits = StandLimits {
        rotation: [-90.0, 90.0],
        tilt: [-95.0, 95.0],
    };
    s.finish(limits, PositionNames::Crown).unwrap();
    drop(s);
    // Turned by hand while off to −120°, then Set Up opens on it again.
    let zero = i32::from(kept(&p).rotation.zero.unwrap());
    let hand = (zero + counts_of(-120.0).round() as i32).rem_euclid(4096) as u16;
    assert!(bus.bus().turn_by_hand(HIGH, hand));
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let bench = Bench::over(info, Controller::new(Box::new(bus.clone())), &p);
    let mut s = SetUp::on(bench, id(), p.clone());
    assert_eq!(
        s.jog(Role::Rotation, -1.0),
        Err(
            "that way takes the rotation further from its limits: press Clockwise to bring it \
             back between them"
                .to_string()
        )
    );
    assert_eq!(position(&bus, HIGH), hand, "nothing moved");
    // Its cable wind isn't known: a guarded step back (Norm 201).
    assert_eq!(s.jog(Role::Rotation, 1.0), Ok(true));
}

#[test]
fn finish_refuses_a_servo_wound_past_its_limits_by_more_than_the_gap() {
    // ±255° reads inside −135..+180 mod a turn, but is wound past an end
    // (Vernon 245): refused, nothing kept, nothing moved.
    for way in [15.0, -15.0] {
        let p = scratch(&format!("wound-{way}"));
        let (bus, mut s) = matched([2048, 2048], &p);
        for _ in 0..17 {
            s.jog(Role::Rotation, way).unwrap();
        }
        let now = s.angles().unwrap()[0];
        assert!((now.abs() - 255.0).abs() < 1.0, "wound to {now}");
        let at = position(&bus, HIGH);
        assert_eq!(
            s.finish(ROOMY, PositionNames::Crown),
            Err(
                "the rotation servo is outside these limits now. Press Set Here again, or jog \
                 it back between them"
                    .to_string()
            )
        );
        assert_eq!(kept(&p).rotation.limits_deg, None);
        assert_eq!(position(&bus, HIGH), at, "nothing moved");
    }
}

#[test]
fn a_free_jog_that_fails_while_it_recentres_keeps_the_zero_true_or_forgets_it() {
    // The rotation 195 counts short of its seam: the second 15° jog
    // recentres it, and the servo stops answering after each packet in
    // turn (Felix 38).
    let (mut failed, mut forgotten) = (0, 0);
    for after in 0..60 {
        let p = scratch(&format!("jog-fails-{after}"));
        let (bus, left, mut s) = failing_matched([2048, 3900], &p);
        s.jog(Role::Rotation, 15.0).unwrap();
        let before = zero_shaft(&bus, &p);
        left.store(after, Ordering::Relaxed);
        if s.jog(Role::Rotation, 15.0).is_err() {
            failed += 1;
        }
        if kept(&p).rotation.zero.is_some() {
            assert_eq!(
                zero_shaft(&bus, &p),
                before,
                "failing after {after} packets"
            );
        } else {
            forgotten += 1;
            assert_eq!(s.angles(), None, "back to Match");
        }
    }
    assert!(failed > 0 && forgotten > 0, "{forgotten} of {failed}");
}

#[test]
fn roles_swapped_after_match_go_back_to_matching_jogs() {
    // Something Else, then Motors with the roles the other way round: the
    // sheet is at Match again, so a jog moves the servo, not a free jog
    // with no direction (Vernon 245).
    let p = scratch("swap-jogs");
    let (bus, mut s) = matched([2048, 2048], &p);
    assert!(s.angles().is_some());
    s.keep_roles(Roles {
        rotation: LOW,
        tilt: HIGH,
    })
    .unwrap();
    assert_eq!(s.angles(), None, "not matched until It Matches again");
    assert_eq!(s.jog(Role::Rotation, 5.0), Ok(true));
    assert_eq!(position(&bus, LOW), 2048 + 57);
    s.matched().unwrap();
    assert!(s.angles().is_some());
}

/// Limits that place a built-in test's stop off the operating range are
/// kept, and the reach check names the stop, the tests that use it and
/// the rotation that would hold it, after the limits that hold them all
/// (Norm 200 on #3144, 7676648348 item 2; Hugh 172's words, (a)).
#[test]
fn the_reach_check_names_the_stops_its_limits_put_off_the_range() {
    let short_low = StandLimits {
        rotation: [-120.0, 230.0],
        tilt: [-95.0, 95.0],
    };
    assert_eq!(
        reach(&short_low, PositionNames::HourDown).unwrap(),
        [
            "Rotation limits from −135° to +210° hold every built-in test.",
            "10:30 Down (Dynamic Poise, 8 and 16 stops) needs rotation −135°, but your limits \
             put it at +225°, outside the range the stand is checked to turn to. To run it, let \
             the rotation reach −135°."
        ]
    );
    let p = scratch("short-low");
    let (_bus, mut s) = matched([2048, 2048], &p);
    assert_eq!(
        s.finish(short_low, PositionNames::HourDown).unwrap().len(),
        2
    );
    assert_eq!(
        kept(&p).rotation.limits_deg,
        Some(short_low.rotation),
        "kept"
    );
    // The limits named hold every built-in test.
    let every = StandLimits {
        rotation: crate::stand::setup::check::HOLDS_EVERY_TEST_DEG,
        tilt: [-95.0, 95.0],
    };
    assert!(reach(&every, PositionNames::HourDown).unwrap().is_empty());
}
