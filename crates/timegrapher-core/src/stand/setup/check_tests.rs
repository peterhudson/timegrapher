//! Set Up's Check, Limits and Copy From Another Stand steps, and the
//! outside-limits check, on a simulated controller (S7b).

use std::fs;

use super::*;
use crate::session::Position;
use crate::stand::controller::Controller;
use crate::stand::feetech::sim::{SimBus, SimServo};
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

/// [`set_up`], with the roles kept and the stand matched where it is.
fn matched(counts: [u16; 2], store: &std::path::Path) -> (SharedSim, SetUp) {
    let (bus, mut s) = set_up(counts, store);
    s.keep_roles(PROTOTYPE).unwrap();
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
fn a_free_jog_ignores_old_limits_and_stops_short_of_a_whole_turn() {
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
    assert!((deg - FREE_REACH_DEG).abs() < 0.1, "{deg}");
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

#[test]
fn finish_refuses_limits_it_cant_keep_and_keeps_nothing() {
    let p = scratch("bad-limits");
    let (_bus, mut s) = matched([2048, 2048], &p);
    let bad = StandLimits {
        tilt: [10.0, 5.0],
        ..ROOMY
    };
    let e = s.finish(bad, PositionNames::Crown).unwrap_err();
    assert_eq!(e, "Tilt: the low limit must be below the high one.");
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
    assert_eq!(
        reach(&short, PositionNames::HourDown).unwrap(),
        ["Rotation needs to reach 12D (+180°). Your limits stop at +170°."]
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
    // Turned by hand while off, to 150°: in the gap.
    let zero = kept(&p).rotation.zero.unwrap();
    let hand = (i32::from(zero) + counts_of(150.0).round() as i32).rem_euclid(4096) as u16;
    assert!(bus.bus().turn_by_hand(HIGH, hand));
    assert_eq!(
        s.outside("Stand B").unwrap().as_deref(),
        Some(
            "Stand B is outside its limits, probably turned by hand while off. Jog it back \
             between them."
        )
    );
    // A jog from the gap stops at the first limit: inside again.
    s.jog(Role::Rotation, -15.0).unwrap();
    for _ in 0..10 {
        if s.outside("Stand B").unwrap().is_none() {
            break;
        }
        s.jog(Role::Rotation, -15.0).unwrap();
    }
    assert_eq!(s.outside("Stand B").unwrap(), None);
}

#[test]
fn a_recentred_servo_keeps_its_taught_counts_where_they_were() {
    let mut s = StandSettings::new(key(), HIGH, LOW);
    s.rotation.zero = Some(4000);
    s.teach(Position::H3, 100, 4090);
    s.shift(HIGH, 200);
    assert_eq!(s.rotation.zero, Some(104));
    assert_eq!((s.taught[0].tilt, s.taught[0].rotation), (100, 194));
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
