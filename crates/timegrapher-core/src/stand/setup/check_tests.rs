//! Set Up's Try It step, Finish and Copy From Another Stand, and the
//! outside-limits check, on a simulated controller (S7b, #3219).

use std::fs;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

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
fn try_counts() -> u16 {
    counts_of(TRY_DEG).round() as u16
}

/// Room for the stand's limits: rotation −135° to +180° (the eight poise
/// stops), tilt ±95°.
const ROOMY: StandLimits = StandLimits {
    rotation: [-135.0, 180.0],
    tilt: [-95.0, 95.0],
};

/// Hugh 189 on #3219: Try It turns to 4:30 down, tilts the clamp toward
/// you, then comes back to 6 Down, the torque off after each.
#[test]
fn try_it_turns_tilts_and_comes_back() {
    let p = scratch("try");
    let (bus, mut s) = matched([2048, 2048], &p);
    let [turned, tilted, rest] = try_poses();
    let zero = |role| match role {
        Role::Rotation => kept(&p).rotation.zero.unwrap(),
        Role::Tilt => kept(&p).tilt.zero.unwrap(),
    };
    s.go_to(turned).unwrap();
    assert_eq!(position(&bus, HIGH), zero(Role::Rotation) + try_counts());
    assert_eq!(position(&bus, LOW), zero(Role::Tilt), "only the rotation");
    assert!(torque_off(&bus));
    s.go_to(tilted).unwrap();
    assert_eq!(position(&bus, LOW), zero(Role::Tilt) + try_counts());
    s.go_to(rest).unwrap();
    let [r, t] = s.angles().unwrap();
    assert!(r.abs() < 0.1 && t.abs() < 0.1, "back at rest: {r}, {t}");
    assert!(torque_off(&bus));
}

/// Vernon 329 on #3234: Escape or Close during Try It stops the stand
/// after the step it is making, short of the pose, torque off.
#[test]
fn a_try_it_move_stops_when_asked() {
    let p = scratch("try-stop");
    let (bus, mut s) = matched([2048, 2048], &p);
    let zero = kept(&p).rotation.zero.unwrap();
    let stop = AtomicBool::new(false);
    let mut steps = 0;
    s.go_to_seen(try_poses()[0], &stop, |_| {
        steps += 1;
        stop.store(true, Ordering::Relaxed);
    })
    .unwrap();
    assert_eq!(steps, 1, "one step, then stopped");
    let at = position(&bus, HIGH);
    assert!(
        at > zero && at < zero + try_counts(),
        "{at} short of the pose"
    );
    assert!(torque_off(&bus));
}

/// Vernon 329 on #3234: Set Up opened again on a stand set up before
/// that rests at its rotation's high limit. The + way has no room, so
/// Which Motor moves it the − way and says so; a way of 0 would read as
/// Reversed whatever picture is tapped.
#[test]
fn which_motor_at_a_high_limit_moves_the_other_way() {
    let p = scratch("show-at-limit");
    let (_bus, mut s) = matched([2048, 2048], &p);
    s.finish(StandLimits::REFERENCE, PositionNames::Crown)
        .unwrap();
    s.keep(|k| k.rotation.limits_deg = Some([-100.0, 0.0]))
        .unwrap();
    let sign = kept(&p).rotation.direction.unwrap().sign();
    assert_eq!(s.show(HIGH), Ok(-sign));
}

/// Vernon 329 on #3234 (Norm's ruled order): back to 6 down the tilt
/// goes first, every tilt goal sent before the first rotation goal.
#[test]
fn try_it_comes_back_tilt_first() {
    let p = scratch("try-back");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.go_to(try_poses()[0]).unwrap();
    s.go_to(try_poses()[1]).unwrap();
    let from = bus.bus().sent().len();
    s.go_to(try_poses()[2]).unwrap();
    let goal_of = |p: &Vec<u8>| (p[4] == 0x03 && p[5] == 42).then_some(p[2]);
    let ids: Vec<u8> = bus.bus().sent()[from..]
        .iter()
        .filter_map(goal_of)
        .collect();
    let last_tilt = ids.iter().rposition(|i| *i == LOW).expect("tilt goals");
    let first_rotation = ids.iter().position(|i| *i == HIGH).expect("rotation goals");
    assert!(last_tilt < first_rotation, "{ids:?}");
}

#[test]
fn try_it_waits_for_match() {
    let p = scratch("try-first");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    assert!(s.go_to(try_poses()[0]).is_err(), "Match first");
    assert_eq!(position(&bus, HIGH), 2048);
    assert!(s.angles().is_none());
}

/// A servo Which Motor found reversed goes down its counts for Try It's
/// clamp toward you.
#[test]
fn try_it_goes_the_way_which_motor_gave() {
    let p = scratch("try-reversed");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_motors([
        Answer {
            bus_id: HIGH,
            way: 1,
            saw: Saw::Clockwise,
        },
        Answer {
            bus_id: LOW,
            way: 1,
            saw: Saw::ClampAway,
        },
    ])
    .unwrap();
    s.matched().unwrap();
    let zero = kept(&p).tilt.zero.unwrap();
    s.go_to(try_poses()[1]).unwrap();
    assert_eq!(position(&bus, LOW), zero - try_counts(), "down its counts");
    assert_eq!(s.angles().map(|a| a[1].round()), Some(45.0));
}

#[test]
fn match_recentres_so_a_free_jog_has_half_a_turn_each_way() {
    let p = scratch("past-seam");
    // The rotation servo rests 196 counts short of the seam: Match puts
    // the seam half a turn away, moving nothing (Norm 216 on #3198).
    let (bus, mut s) = matched([2048, 3900], &p);
    assert_ne!(bus.bus().offset(HIGH), Some(0), "recentred at Match");
    let offset = bus.bus().offset(HIGH);
    for _ in 0..3 {
        assert!(s.jog(Role::Rotation, 15.0).unwrap());
    }
    assert_eq!(bus.bus().offset(HIGH), offset, "no jog recentres");
    let now = position(&bus, HIGH);
    let zero = kept(&p).rotation.zero.unwrap();
    assert_eq!(i32::from(now) - i32::from(zero), 3 * 171);
    let deg = s.angles().unwrap()[0];
    assert!((deg - 45.0).abs() < 0.2, "{deg}");
    assert!(torque_off(&bus));
}
/// Free steps of the rotation `way` after Match until one is
/// refused: why, the last reading, and every goal sent to it.
fn steps_until_refused(bus: &SharedSim, s: &mut SetUp, way: f64) -> (String, f64, Vec<u16>) {
    let sent = bus.bus().sent().len();
    let e = loop {
        if let Err(e) = s.jog(Role::Rotation, way) {
            break e;
        }
    };
    let deg = s.angles().unwrap()[0];
    let goals = (bus.bus().sent()[sent..].iter())
        .filter(|p| p[4] == 0x03 && p[2] == HIGH && p[5] == 42)
        .map(|p| u16::from_le_bytes([p[6], p[7]]))
        .collect();
    (e, deg, goals)
}

/// Norm 216 on #3198, (5): after Match the rotation's free steps
/// run each way until the seam refuses one, within a step of +191.25°
/// and of −168.75°, the same point, and the servo never crosses raw
/// count 4095 to 0 on the way.
#[test]
fn after_match_free_steps_stop_within_a_step_of_the_seam() {
    let step = deg_of_counts(counts_of(15.0).round() as i32);
    for (way, seam) in [(15.0, 191.25), (-15.0, -168.75)] {
        let p = scratch(&format!("to-seam-{way}"));
        let (bus, mut s) = matched([2048, 2048], &p);
        let offset = bus.bus().offset(HIGH);
        let (e, deg, goals) = steps_until_refused(&bus, &mut s, way);
        let back = if way > 0.0 {
            "Anticlockwise"
        } else {
            "Clockwise"
        };
        assert_eq!(
            e,
            format!(
                "The rotation goes no further this way: past here the stand can't tell its \
                 angle. Press {back} to go back."
            )
        );
        let short = (seam - deg) * way.signum();
        assert!(short > 0.0 && short <= step, "{way}: {deg}");
        assert!(
            goals
                .windows(2)
                .all(|w| w[1] == w[0] || (w[1] > w[0]) == (way > 0.0)),
            "{way}: never across the seam: {goals:?}"
        );
        assert_eq!(bus.bus().offset(HIGH), offset, "no step recentred");
    }
}

/// Norm 216's follow-up on #3198: each seam starts 30° from 6 Down, on the
/// side Try It turns to. Match centres both, so Try It's 45° moves pass
/// without crossing a seam.
#[test]
fn a_seam_30_degrees_from_6_down_still_lets_try_it_pass() {
    let near_seam = counts_of(30.0).round() as u16;
    let p = scratch("seam-30");
    let (bus, mut s) = matched([4096 - near_seam, 4096 - near_seam], &p);
    for pose in try_poses() {
        s.go_to(pose).unwrap();
    }
    assert!(s.angles().is_some(), "tried");
    let k = kept(&p);
    assert_eq!(k.rotation.direction, Some(Direction::Forward));
    assert_eq!(k.tilt.direction, Some(Direction::Forward));
    assert!(torque_off(&bus));
}

#[test]
fn a_free_jog_ignores_old_limits_and_stops_at_the_seam() {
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
    let zero = kept(&p).rotation.zero.unwrap();
    assert_eq!(position(&bus, HIGH), zero + 57, "past the old limit");
    // On until the seam, where Match centred it for the reference limits:
    // no reach is kept or needed (plan #3198).
    let e = loop {
        if let Err(e) = s.jog(Role::Rotation, 15.0) {
            break e;
        }
    };
    assert_eq!(
        e,
        "The rotation goes no further this way: past here the stand can't tell its angle. \
         Press Anticlockwise to go back."
    );
    let deg = s.angles().unwrap()[0];
    assert!(deg > 191.25 - 15.0 && deg < 191.25, "{deg}");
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
    for role in ROLES {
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
    // Over a full turn is said so, never a negative angle left, and a gap
    // just short of the least never reads as enough (#3108).
    for (rotation, words) in [
        ([-400.0, 30.0], "span 430°, more than a full turn"),
        ([-170.0, 200.0], "span 370°, more than a full turn"),
        ([-163.8, 186.3], "leave 9.9° of the turn"),
        ([-163.8, 186.24], "leave 9.9° of the turn"),
    ] {
        let e = reach(&StandLimits { rotation, ..ROOMY }, PositionNames::Crown).unwrap_err();
        assert_eq!(
            e,
            format!("Rotation: the limits {words}. Leave at least 10° the stand never enters.")
        );
    }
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
        ["Rotation needs to reach 12 Down (+180°). Your limits stop at +170°."]
    );
    let low_tilt = StandLimits {
        rotation: [-135.0, 180.0],
        tilt: [-30.0, 30.0],
    };
    let words = reach(&low_tilt, PositionNames::Crown).unwrap();
    assert_eq!(
        words,
        [
            "Tilt needs to reach DU (−90°). Your limits stop at −30°.",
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
        Err("Tilt: the limits must include 6 Down (0°).".to_string())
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

/// Vernon 329 on #3234: a set-up stand on other bus IDs is no twin; on
/// the same IDs it is.
#[test]
fn a_twin_is_on_the_same_bus_ids_only() {
    let p = scratch("twin-ids");
    let (_bus, s) = set_up([2048, 2048], &p);
    let mut far = StandSettings::new(ControllerKey::Sim(3), 3, 4);
    far.rotation.direction = Some(Direction::Forward);
    far.rotation.zero = Some(1000);
    far.rotation.limits_deg = Some([-140.0, 185.0]);
    far.tilt.direction = Some(Direction::Forward);
    far.tilt.zero = Some(3000);
    far.tilt.limits_deg = Some([-90.0, 92.0]);
    StandStore::update_at(&p, |st| {
        st.set(far);
        Ok(())
    })
    .unwrap();
    assert_eq!(s.twin(), None, "set up, but on 3 and 4");
    let near = other_stand(&p);
    assert_eq!(s.twin(), Some(near));
}

/// #3445: a stand with Which Motor's answers of its own has no twin, set
/// up all the way or not, so opening Set Up on it copies nothing over its
/// motors and limits.
#[test]
fn a_stand_with_its_own_answers_has_no_twin() {
    let p = scratch("twin-own");
    let (_bus, mut s) = set_up([2048, 2048], &p);
    let near = other_stand(&p);
    assert_eq!(s.twin(), Some(near), "new: copied");
    let answer = |bus_id, saw| Answer {
        bus_id,
        way: 1,
        saw,
    };
    s.keep_motors([answer(LOW, Saw::ClampToward), answer(HIGH, Saw::Clockwise)])
        .unwrap();
    assert_eq!(s.twin(), None, "its own answers, not yet matched");
    // One motor's answer alone is its own too.
    for keep_rotation in [true, false] {
        StandStore::update_at(&p, |st| {
            let mut own = st.get(&s.id).unwrap().clone();
            own.rotation.direction = keep_rotation.then_some(Direction::Forward);
            own.tilt.direction = (!keep_rotation).then_some(Direction::Forward);
            st.set(own);
            Ok(())
        })
        .unwrap();
        assert_eq!(s.twin(), None, "rotation's: {keep_rotation}");
    }
}

#[test]
fn copy_from_another_stand_keeps_match_and_try_it() {
    let p = scratch("copy");
    let (bus, mut s) = set_up([2048, 2048], &p);
    let from = other_stand(&p);
    assert_eq!(s.copies(), vec![from.clone()]);
    let copied = s.copy_from(&from).unwrap();
    assert_eq!(
        copied,
        Roles {
            rotation: LOW,
            tilt: HIGH
        },
        "lower bus ID for lower bus ID"
    );
    let ours = StandStore::load_from(&p)
        .unwrap()
        .get(&id())
        .unwrap()
        .clone();
    assert_eq!(ours.rotation.direction, Some(Direction::Reversed));
    assert_eq!(ours.tilt.direction, Some(Direction::Forward));
    // Match and Try It still run: no zero, no limits kept yet.
    assert_eq!((ours.rotation.zero, ours.tilt.zero), (None, None));
    assert_eq!(
        (ours.rotation.limits_deg, ours.tilt.limits_deg),
        (None, None)
    );
    assert!(s.go_to(try_poses()[0]).is_err(), "Match first");
    s.matched().unwrap();
    // Try It turns the copied way: reversed, down its counts.
    let ours = StandStore::load_from(&p)
        .unwrap()
        .get(&id())
        .unwrap()
        .clone();
    let zero = ours.rotation.zero.unwrap();
    s.go_to(try_poses()[0]).unwrap();
    assert_eq!(position(&bus, LOW), zero - try_counts());
    s.go_to(try_poses()[2]).unwrap();
    s.finish(StandLimits::REFERENCE, PositionNames::Crown)
        .unwrap();
    assert_eq!(s.kept_limits(), Some(StandLimits::REFERENCE));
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
            "Stand B is outside its limits. Press Clockwise \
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
            "Stand B is outside its limits. Press Clamp Away From \
             You to bring the tilt back between them."
        )
    );
}

#[test]
fn a_recentred_servo_keeps_its_zero_where_it_was() {
    let mut s = StandSettings::new(key(), HIGH, LOW);
    s.rotation.zero = Some(4000);
    s.shift(HIGH, 200);
    assert_eq!(s.rotation.zero, Some(104));
    s.shift(9, 50);
    assert_eq!(s.rotation.zero, Some(104), "another servo changes nothing");
}

/// Hugh 189 on #3219: Try It turns 45° clockwise to 4:30 down, tilts
/// 45° the clamp toward you there, then comes back to 6 Down, and says so in
/// the user's position names.
#[test]
fn try_its_poses_turn_then_tilt_then_come_back() {
    let rest = rest_pose();
    let turned = Pose {
        rotation_deg: 45.0,
        tilt_deg: 0.0,
    };
    let tilted = Pose {
        rotation_deg: 45.0,
        tilt_deg: 45.0,
    };
    assert_eq!(try_poses(), [turned, tilted, rest]);
    assert_eq!(
        try_words(0, PositionNames::HourDown),
        "Turning to 4:30 Down…"
    );
    assert_eq!(
        try_words(1, PositionNames::HourDown),
        "Tilting the clamp toward you…"
    );
    assert_eq!(
        try_words(2, PositionNames::HourDown),
        "Coming back to 6 Down…"
    );
    assert_eq!(try_words(0, PositionNames::HourUp), "Turning to 10:30 Up…");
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
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.bus.set_reply_wait(wait)
    }
}

/// [`failing_roles`], matched.
fn failing_matched(
    counts: [u16; 2],
    store: &std::path::Path,
) -> (SharedSim, Arc<AtomicUsize>, SetUp) {
    let (bus, left, mut s) = failing_roles(counts, store);
    s.matched().unwrap();
    (bus, left, s)
}

/// A Set Up over a bus that fails once `left` runs out (`usize::MAX`
/// until the test sets it), its roles kept.
fn failing_roles(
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
    // Match left the rotation's seam at +191.25°, inside these limits, so
    // Finish recentres it; the servo stops answering after each packet in
    // turn (Felix 38), until a run has packets enough to finish.
    let past_seam = StandLimits {
        rotation: [-120.0, 230.0],
        ..ROOMY
    };
    let (mut failed, mut forgotten, mut finished) = (0, 0, false);
    for after in 0..80 {
        let p = scratch(&format!("fails-{after}"));
        let (bus, left, mut s) = failing_matched([2048, 300], &p);
        let before = zero_shaft(&bus, &p);
        left.store(after, Ordering::Relaxed);
        match s.finish(past_seam, PositionNames::Crown) {
            Err(_) => failed += 1,
            Ok(_) => finished = true,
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
    assert!(
        finished,
        "a run had packets enough: every packet was failed after"
    );
    assert!(failed > 10, "runs fail part way: {failed}");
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
    for _ in 0..11 {
        s.jog(Role::Rotation, 15.0).unwrap();
        let settled = position(&bus, HIGH) + 2;
        assert!(bus.bus().turn_by_hand(HIGH, settled));
    }
    // The next jog reads where it settled before it moves on.
    s.jog(Role::Rotation, 0.1).unwrap();
    let now = s.angles().unwrap()[0];
    let off = off_reading(now, &bus, &p);
    assert!(off.abs() < 0.1, "Now {now} is {off}° off the servo");
    assert!(now > 167.0, "settles counted: {now}");
    // Set Here, then Finish: the limit holds where the servo is.
    let here = StandLimits {
        rotation: [-135.0, now],
        ..ROOMY
    };
    s.finish(here, PositionNames::Crown).unwrap();
    assert_eq!(kept(&p).rotation.limits_deg, Some([-135.0, now]));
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
    assert_eq!(s.jog(Role::Rotation, 1.0), Ok(true));
}
#[test]
fn a_match_that_fails_while_it_recentres_keeps_the_zero_true_or_forgets_it() {
    // The rotation 196 counts short of its seam: Match recentres it, and
    // the servo stops answering after each packet in turn (Felix 38).
    let (mut failed, mut forgotten) = (0, 0);
    for after in 0..60 {
        let p = scratch(&format!("match-fails-{after}"));
        let (bus, left, mut s) = failing_roles([2048, 3900], &p);
        let shaft = (position(&bus, HIGH) + bus.bus().offset(HIGH).unwrap()) % 4096;
        left.store(after, Ordering::Relaxed);
        if s.matched().is_err() {
            failed += 1;
        }
        if kept(&p).rotation.zero.is_some() {
            assert_eq!(zero_shaft(&bus, &p), shaft, "failing after {after} packets");
        } else {
            forgotten += 1;
            assert_eq!(s.angles(), None, "back to Match");
        }
    }
    assert!(failed > 0 && forgotten > 0, "{forgotten} of {failed}");
}

#[test]
fn roles_swapped_after_match_go_back_to_matching_jogs() {
    // Which Motor again, with the roles the other way round: the sheet is
    // at Match again, so a jog moves the servo, not a free jog with no
    // direction (Vernon 245).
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

/// Plan #3198, step 1: Finish with the reference limits leaves the
/// rotation's seam at +191.25°, 11.25° past the poise stop at +180°, and
/// the tilt's at 180°, wherever the encoders started.
#[test]
fn finish_with_the_reference_limits_leaves_the_seam_at_191_25() {
    for start in [[2048, 2048], [300, 3900], [4000, 100]] {
        let p = scratch(&format!("reference-{}", start[0]));
        let (_bus, mut s) = matched(start, &p);
        let missed = s
            .finish(StandLimits::REFERENCE, PositionNames::Crown)
            .unwrap();
        assert!(missed.is_empty(), "{missed:?}");
        let k = kept(&p);
        assert_eq!(k.rotation.limits_deg, Some([-163.75, 186.25]));
        assert_eq!(k.tilt.limits_deg, Some([-95.0, 95.0]));
        // The angle raw count 0 stands at: the seam.
        let seam = |servo: &StandSettings, role: Role| {
            let sv = match role {
                Role::Rotation => &servo.rotation,
                Role::Tilt => &servo.tilt,
            };
            let sign = sv.direction.map_or(1, |d| d.sign());
            let counts = (-sign * i32::from(sv.zero.unwrap())).rem_euclid(4096);
            f64::from(counts) * 360.0 / 4096.0
        };
        let one_count = 360.0 / 4096.0;
        let rot = seam(&k, Role::Rotation);
        assert!((rot - 191.25).abs() <= one_count, "{start:?}: {rot}");
        let tilt = seam(&k, Role::Tilt);
        assert!((tilt - 180.0).abs() <= one_count, "{start:?}: {tilt}");
        let stand = k.stand().unwrap();
        assert!(stand.axis(Role::Rotation).seam_in_gap());
    }
}

/// Walter 224 on #3205: a held Fast tilt jog on Limits ran to +308°.
/// Norm 216 on #3198: after Match the tilt's jogs stop at its reference
/// limits, ±95° since #3209, and a held jog either way rests there,
/// torque off.
#[test]
fn a_held_tilt_jog_stops_at_95_degrees() {
    for way in [1.0, -1.0] {
        let p = scratch(&format!("tilt-held-{way}"));
        let (bus, mut s) = matched([2048, 2048], &p);
        let stop = AtomicBool::new(false);
        let (edge, back) = if way > 0.0 {
            ("+95°", "Clamp Away From You")
        } else {
            ("−95°", "Clamp Toward You")
        };
        let words = format!(
            "The tilt goes no further this way: {edge} is as far as it tilts. Press {back} to go \
             back."
        );
        assert_eq!(s.hold(Role::Tilt, way, &stop), Err(words.clone()));
        let deg = s.angles().unwrap()[1];
        assert!((deg - 95.0 * way).abs() < 0.1, "{way}: {deg}");
        assert_eq!(s.jog(Role::Tilt, 15.0 * way), Err(words), "no further");
        assert!(s.jog(Role::Tilt, -way).unwrap(), "back in goes");
        assert!(torque_off(&bus));
    }
}

/// Vernon 321 on #3221, now at Match (#3219): Match centres the seams;
/// one that fails and forgets the zero leaves Set Up at Match, so its
/// jogs are Match's again, not refused with "match the stand first".
#[test]
fn a_failed_centring_at_match_goes_back_to_match() {
    let mut forgotten = 0;
    for after in 0..80 {
        let p = scratch(&format!("centre-fails-{after}"));
        let (_bus, left, mut s) = failing_roles([2048, 2048], &p);
        left.store(after, Ordering::Relaxed);
        let failed = s.matched().is_err();
        left.store(usize::MAX, Ordering::Relaxed);
        if failed && kept(&p).rotation.zero.is_none() {
            forgotten += 1;
            assert_eq!(s.angles(), None, "back to Match");
            assert_eq!(s.jog(Role::Rotation, 1.0), Ok(true), "after {after}");
        }
    }
    assert!(forgotten > 0, "some runs forget the zero");
}

/// Hugh 211 on #3357: Set Up reaching Match on a stand whose position the
/// app knows turns it to 6 Down first, by a test's move, so Match pressed
/// without a jog keeps the zeros it had. Mid-take the stand stands at the
/// take's position, here 3 Down. A stand nobody has confirmed, or one
/// this Set Up has changed, isn't turned. Each case its own controller,
/// so no other test shares its confirmation.
#[test]
fn match_turns_a_known_stand_to_6_down_first() {
    let set_up_at = |n: usize, p: &std::path::Path| {
        let (bus, mut s) = set_up([2048, 300], p);
        let key = ControllerKey::Sim(n);
        let sid = StandId::new(key.clone(), LOW, HIGH);
        s.id = sid.clone();
        s.bench = Bench::over(
            ControllerInfo {
                port: format!("sim:{n}"),
                key: key.clone(),
                product: None,
                usb_ids: None,
            },
            Controller::new(Box::new(bus.clone())),
            p,
        );
        s.bench.reload(p);
        s.keep_roles(PROTOTYPE).unwrap();
        s.matched().unwrap();
        s.finish(StandLimits::REFERENCE, PositionNames::Crown)
            .unwrap();
        let three = Position::H9.code();
        let rotation = Some(PROTOTYPE.rotation);
        s.bench.move_to(Target::Position(three), rotation).unwrap();
        let reopen = |bus: &SharedSim| {
            let info = ControllerInfo {
                port: format!("sim:{n}"),
                key: key.clone(),
                product: None,
                usb_ids: None,
            };
            let bench = Bench::over(info, Controller::new(Box::new(bus.clone())), p);
            SetUp::on(bench, sid.clone(), p.to_path_buf())
        };
        drop(s);
        let again = reopen(&bus);
        (bus, again, sid)
    };
    let stop = || Arc::new(AtomicBool::new(false));
    let at = |bus: &SharedSim, p: &std::path::Path| {
        let stand = kept(p).stand().expect("set up");
        ROLES.map(
            |role| match stand.axis(role).reading(position(bus, PROTOTYPE.of(role))) {
                Reading::Inside { deg } => deg,
                r => panic!("{role:?} {r:?}"),
            },
        )
    };

    // Nobody has said it matches its drawing: Match is by eye, as before.
    let p = scratch("to-drawing-unknown");
    let (bus, mut s, _) = set_up_at(41, &p);
    let before = at(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    assert_eq!(s.turn_to_drawing(stop()), Ok(false));
    assert_eq!(at(&bus, &p), before, "not turned");
    assert!((before[0] - 90.0).abs() < 0.1, "at 3 Down: {before:?}");

    // Confirmed: Which Motor answered the same way, then Match turns it
    // to 6 Down, and Match pressed there keeps the same zeros.
    let p = scratch("to-drawing-known");
    let (bus, mut s, sid) = set_up_at(42, &p);
    crate::stand::turn::confirm(&sid);
    let zeros = |p: &std::path::Path| {
        let k = kept(p);
        (k.rotation.zero, k.tilt.zero)
    };
    let kept_zeros = zeros(&p);
    s.keep_roles(PROTOTYPE).unwrap();
    assert_eq!(s.turn_to_drawing(stop()), Ok(true));
    for deg in at(&bus, &p) {
        assert!(deg.abs() < 0.1, "at 6 Down: {deg}");
    }
    assert!(torque_off(&bus));
    // A real servo arrives a few counts off (Norm 258 on #3386): Match
    // pressed with no jog keeps the kept zeros, not the arrival error.
    let nudge = |bus: &SharedSim| {
        for id in [LOW, HIGH] {
            let to = position(bus, id) + 5;
            assert!(bus.bus().turn_by_hand(id, to));
        }
    };
    nudge(&bus);
    s.matched().unwrap();
    assert!(!s.changed(), "Match at the drawing's pose changed nothing");
    assert_eq!(zeros(&p), kept_zeros);

    // Turned again, then a jog out and back: Match matches where the
    // stand is, as today, so the same 5 counts off are kept as the
    // zeros, a change.
    assert_eq!(s.turn_to_drawing(stop()), Ok(true));
    s.jog(Role::Rotation, 1.0).unwrap();
    s.jog(Role::Rotation, -1.0).unwrap();
    nudge(&bus);
    let raw = (position(&bus, HIGH), position(&bus, LOW));
    s.matched().unwrap();
    assert!(s.changed());
    assert_eq!(zeros(&p), (Some(raw.0), Some(raw.1)));

    // Changed in this Set Up: no longer known, not turned.
    let before = position(&bus, HIGH);
    assert_eq!(s.turn_to_drawing(stop()), Ok(false));
    assert_eq!(position(&bus, HIGH), before);

    // Stopped (the E-STOP, Space, a click outside) as the turn starts
    // (Vernon 404 on #3386): the controller's stop is set, so it moves
    // nothing; the failed turn loses the app's track of the stand; and
    // the stop is the turn's only, so a jog after it, the flag still set,
    // moves.
    let p = scratch("to-drawing-stopped");
    let (bus, mut s, sid) = set_up_at(43, &p);
    crate::stand::turn::confirm(&sid);
    let before = at(&bus, &p);
    let stopped = Arc::new(AtomicBool::new(true));
    assert!(s.turn_to_drawing(Arc::clone(&stopped)).is_err());
    assert_eq!(at(&bus, &p), before, "not turned");
    assert!(!crate::stand::turn::confirmed(&sid), "track lost");
    assert!(s.jog(Role::Tilt, 1.0).unwrap(), "the stop was the turn's");
    assert!(stopped.load(Ordering::Relaxed));
    // Not confirmed now, so the next Set Up matches by eye.
    assert_eq!(s.turn_to_drawing(stop()), Ok(false));
}

/// Vernon 416: Esc as Finish brings the stand back to 6 Down moves
/// neither servo on, their torque off, by the controller's stop
/// (`stop_part_way_leaves_the_stand_where_it_is_torque_off`). The app
/// loses track of the stand, and Finish asked again brings it there.
#[test]
fn finish_stops_when_asked_and_can_be_asked_again() {
    let p = scratch("finish-stop");
    // Its own controller, so no other test shares its confirmation.
    let (bus, _) = set_up([2048, 2048], &p);
    let key = ControllerKey::Sim(44);
    let sid = StandId::new(key.clone(), LOW, HIGH);
    let info = ControllerInfo {
        port: "sim:44".into(),
        key,
        product: None,
        usb_ids: None,
    };
    let bench = Bench::over(info, Controller::new(Box::new(bus.clone())), &p);
    let mut s = SetUp::on(bench, sid.clone(), p.clone());
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    s.go_to(try_poses()[0]).unwrap();
    s.go_to(try_poses()[1]).unwrap();
    crate::stand::turn::confirm(&sid);
    let at = |bus: &SharedSim| [LOW, HIGH].map(|id| position(bus, id));
    let before = at(&bus);
    let stop = Arc::new(AtomicBool::new(true));
    s.stop_on(Arc::clone(&stop));
    let finish = |s: &mut SetUp| s.finish(StandLimits::REFERENCE, PositionNames::Crown);
    let e = finish(&mut s).unwrap_err();
    assert!(e.contains("was stopped before it arrived"), "{e}");
    assert_eq!(at(&bus), before, "neither servo moved");
    assert!(torque_off(&bus));
    assert!(!crate::stand::turn::confirmed(&sid), "track lost");
    // Cleared, as the person presses Yes again.
    stop.store(false, Ordering::Relaxed);
    finish(&mut s).unwrap();
    let k = kept(&p);
    assert_eq!(Some(position(&bus, LOW)), k.tilt.zero);
    assert_eq!(Some(position(&bus, HIGH)), k.rotation.zero);
    assert!(torque_off(&bus));
}

/// Every other move of Set Up's stops at the E-STOP too: Which Motor's,
/// a jog, Try It's, and the turn to 6 Down's own stop leaves it on.
#[test]
fn no_move_of_set_up_starts_while_the_e_stop_is_on() {
    let p = scratch("e-stop-moves");
    let (bus, mut s) = matched([2048, 2048], &p);
    let e_stop = Arc::new(AtomicBool::new(false));
    s.stop_on(Arc::clone(&e_stop));
    assert_eq!(s.turn_to_drawing(Arc::default()), Ok(false));
    e_stop.store(true, Ordering::Relaxed);
    let before = [LOW, HIGH].map(|id| position(&bus, id));
    let stopped = |r: Result<(), String>| {
        let e = r.expect_err("it moved");
        assert!(e.contains("was stopped before it arrived"), "{e}");
    };
    stopped(s.show(LOW).map(|_| ()));
    stopped(s.show(HIGH).map(|_| ()));
    stopped(s.jog(Role::Rotation, 10.0).map(|_| ()));
    stopped(s.go_to(try_poses()[0]));
    assert_eq!([LOW, HIGH].map(|id| position(&bus, id)), before);
    assert!(torque_off(&bus));
    e_stop.store(false, Ordering::Relaxed);
    s.show(LOW).unwrap();
    s.go_to(try_poses()[0]).unwrap();
}

/// The turn to 6 Down has a stop of its own; after it, the E-STOP stops
/// Set Up's moves again (Vernon 416).
#[test]
fn the_turn_to_6_down_gives_the_e_stop_back() {
    let p = scratch("e-stop-given-back");
    let (bus, mut s) = set_up([2048, 2048], &p);
    let key = ControllerKey::Sim(45);
    s.id = StandId::new(key.clone(), LOW, HIGH);
    let info = ControllerInfo {
        port: "sim:45".into(),
        key,
        product: None,
        usb_ids: None,
    };
    s.bench = Bench::over(info, Controller::new(Box::new(bus.clone())), &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    s.finish(StandLimits::REFERENCE, PositionNames::Crown)
        .unwrap();
    // As the next Set Up finds it: known, nothing changed yet.
    s.changed = false;
    crate::stand::turn::confirm(&s.id);
    let e_stop = Arc::new(AtomicBool::new(false));
    s.stop_on(Arc::clone(&e_stop));
    assert_eq!(s.turn_to_drawing(Arc::default()), Ok(true));
    e_stop.store(true, Ordering::Relaxed);
    let before = position(&bus, HIGH);
    let e = s.jog(Role::Rotation, 10.0).expect_err("it moved");
    assert!(e.contains("was stopped before it arrived"), "{e}");
    assert_eq!(position(&bus, HIGH), before);
}

/// The E-STOP as Match centres a servo's seam: the servo isn't turned,
/// its zero still is where the person matched it, and Match pressed
/// again, with nothing moved since, finishes and brings it back there.
#[test]
fn match_stopped_keeps_where_it_was_matched() {
    let p = scratch("match-stop");
    let (bus, mut s) = set_up([2048, 300], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    // Where the rotation's shaft is, whatever recentring did to its count.
    let shaft = |bus: &SharedSim| {
        let offset = bus.bus().offset(HIGH).expect("servo on the bus");
        (position(bus, HIGH) + offset) % 4096
    };
    let matched_at = shaft(&bus);
    let e_stop = Arc::new(AtomicBool::new(true));
    s.stop_on(Arc::clone(&e_stop));
    let e = s.matched().unwrap_err();
    assert!(e.contains("was stopped before it arrived"), "{e}");
    assert_eq!(shaft(&bus), matched_at, "not turned");
    assert!(torque_off(&bus));
    // As if it had been stopped part way to the middle of its limits.
    let there = position(&bus, HIGH) + 100;
    assert!(bus.bus().turn_by_hand(HIGH, there));
    e_stop.store(false, Ordering::Relaxed);
    s.matched().unwrap();
    assert_eq!(shaft(&bus), matched_at, "back where it was matched");
    let [r, t] = s.angles().unwrap();
    assert!(r.abs() < 0.1 && t.abs() < 0.1, "{r}, {t}");
}

/// A bus that sets the E-STOP as the packet after `left` more goes out,
/// and with `lost`, loses every answer while the E-STOP is on.
struct Stopping {
    bus: SharedSim,
    left: Arc<AtomicUsize>,
    lost: bool,
    e_stop: Arc<AtomicBool>,
}

impl ByteStream for Stopping {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        match self.left.load(Ordering::Relaxed) {
            0 => self.e_stop.store(true, Ordering::Relaxed),
            usize::MAX => {}
            left => self.left.store(left - 1, Ordering::Relaxed),
        }
        self.bus.write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if self.lost && self.e_stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.bus.read_exact(buf)
    }
    fn set_reply_wait(&mut self, wait: std::time::Duration) -> io::Result<()> {
        self.bus.set_reply_wait(wait)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.bus.clear_input()
    }
}

/// A stand set up before, at 3 Down, whose next Match is stopped after
/// `after` packets ([`Stopping`]). Gives the Set Up it was pressed in, the
/// E-STOP lifted again, and whether Match failed.
fn match_cut_short(after: usize, lost: bool, store: &std::path::Path) -> (SetUp, bool) {
    let (bus, mut s) = matched([2048, 300], store);
    s.finish(StandLimits::REFERENCE, PositionNames::Crown)
        .unwrap();
    let three = Target::Position(Position::H9.code());
    s.bench.move_to(three, Some(HIGH)).unwrap();
    let e_stop = Arc::new(AtomicBool::new(false));
    let left = Arc::new(AtomicUsize::new(after));
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let stream = Stopping {
        bus,
        left: Arc::clone(&left),
        lost,
        e_stop: Arc::clone(&e_stop),
    };
    let bench = Bench::over(info, Controller::new(Box::new(stream)), store);
    let mut s = SetUp::on(bench, id(), store.to_path_buf());
    s.stop_on(Arc::clone(&e_stop));
    let failed = s.matched().is_err();
    left.store(usize::MAX, Ordering::Relaxed);
    e_stop.store(false, Ordering::Relaxed);
    (s, failed)
}

/// Match stopped at each packet in turn, then Set Up closed: the stand
/// either makes every turn a plan can ask for, or isn't set up until it is
/// matched again, so no plan starts on it and ends at 180° (#3571).
#[test]
fn a_stand_ready_after_a_stopped_match_refuses_no_turn() {
    let (ready, not) = (AtomicUsize::new(0), AtomicUsize::new(0));
    side_by_side(120, |after| {
        let p = scratch(&format!("match-cut-{after}"));
        let (mut s, failed) = match_cut_short(after, false, &p);
        if !kept(&p).set_up() {
            not.fetch_add(1, Ordering::Relaxed);
            s.matched().unwrap();
            assert!(kept(&p).set_up(), "matched again, after {after}");
        } else if failed {
            ready.fetch_add(1, Ordering::Relaxed);
        }
        for deg in [-90.0, 90.0, 180.0, 0.0] {
            let to = Target::Angles {
                tilt_deg: Some(0.0),
                rotation_deg: Some(deg),
            };
            let turned = s.bench.move_to(to, Some(HIGH));
            assert!(turned.is_ok(), "after {after}, to {deg}°: {turned:?}");
        }
    });
    let (ready, not) = (ready.into_inner(), not.into_inner());
    assert!(ready > 0 && not > 0, "{ready} ready, {not} not");
}

/// The E-STOP on and an answer lost at the same packet of Match: a zero
/// may be forgotten, and the next Match works all the same (#3571).
#[test]
fn match_after_a_stop_that_lost_an_answer_works() {
    let forgotten = AtomicUsize::new(0);
    side_by_side(120, |after| {
        let p = scratch(&format!("match-lost-{after}"));
        let (mut s, failed) = match_cut_short(after, true, &p);
        let k = kept(&p);
        if failed && k.rotation.zero.and(k.tilt.zero).is_none() {
            forgotten.fetch_add(1, Ordering::Relaxed);
        }
        let again = s.matched();
        assert!(again.is_ok(), "after {after}: {again:?}");
    });
    assert!(forgotten.into_inner() > 0, "some runs forget a zero");
}

/// `one` for each of 0..`n`, sixteen at a time: a stand's moves are waits,
/// so they wait together.
fn side_by_side(n: usize, one: impl Fn(usize) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..16 {
            s.spawn(|| loop {
                match next.fetch_add(1, Ordering::Relaxed) {
                    i if i < n => one(i),
                    _ => return,
                }
            });
        }
    });
}

/// A stand found past its seam stays so through a jog, the long way round
/// among them, until Match, where the person sees its lead (Norm 262 on
/// #3659).
#[test]
fn only_match_makes_a_stand_past_its_seam_known_again() {
    let p = scratch("match-past");
    let (bus, mut s) = matched([2048, 2048], &p);
    let zero = i32::from(kept(&p).rotation.zero.unwrap());
    let at = |deg: f64| (zero + counts_of(deg).round() as i32).rem_euclid(4096) as u16;
    assert!(bus.bus().turn_by_hand(HIGH, at(180.0)));
    assert!(s.bench.controller().read_known(HIGH).is_ok());
    assert!(bus.bus().turn_by_hand(HIGH, at(-162.0)));
    assert!(s.bench.controller().read_known(HIGH).is_err());
    for _ in 0..11 {
        assert_eq!(s.jog(Role::Rotation, 15.0), Ok(true));
        assert!(s.bench.controller().past(&[LOW, HIGH]));
    }
    s.bench.controller().recentre_here(HIGH).unwrap();
    assert!(s.bench.controller().read_known(HIGH).is_err(), "recentred");
    s.matched().unwrap();
    assert!(!s.bench.controller().past(&[LOW, HIGH]));
}
