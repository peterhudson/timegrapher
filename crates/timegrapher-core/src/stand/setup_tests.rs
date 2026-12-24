//! Set Up's Which Motor and Match steps on a simulated controller: the
//! roles and directions come from the pictures the user tapped, jogs go
//! the way the user sees them, a
//! held jog stops when let go and at a limit, and Match keeps where each
//! servo reads as its zero.

use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::stand::controller::Controller;
use crate::stand::feetech::sim::{SimBus, SimServo};
use crate::stand::geometry::Direction;
use crate::stand::port::{ControllerInfo, ControllerKey, SharedSim};
use crate::stand::store;

const LOW: u8 = 1;
const HIGH: u8 = 2;

fn key() -> ControllerKey {
    ControllerKey::Sim(1)
}

fn id() -> StandId {
    StandId::new(key(), LOW, HIGH)
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-setup-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d.join(store::STORE_FILE)
}

/// A Set Up of a simulated stand with servos on bus IDs 1 and 2 at
/// `counts`, keeping its settings in `store`.
fn set_up(counts: [u16; 2], store: &std::path::Path) -> (SharedSim, SetUp) {
    let servos = vec![
        SimServo::new(LOW, counts[0]),
        SimServo::new(HIGH, counts[1]),
    ];
    set_up_on(servos, store)
}

/// A Set Up of the stand on bus IDs 1 and 2, on a simulated bus with
/// `servos`.
fn set_up_on(servos: Vec<SimServo>, store: &std::path::Path) -> (SharedSim, SetUp) {
    let bus = SharedSim::new(SimBus::new(servos));
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let bench = Bench::over(info, Controller::new(Box::new(bus.clone())), store);
    (bus, SetUp::on(bench, id(), store.to_path_buf()))
}

/// The goals sent to servo `id`.
fn goals(bus: &SharedSim, id: u8) -> Vec<u16> {
    (bus.bus().sent().iter())
        .filter(|p| p[4] == 0x03 && p[2] == id && p[5] == 42)
        .map(|p| u16::from_le_bytes([p[6], p[7]]))
        .collect()
}

fn position(bus: &SharedSim, id: u8) -> u16 {
    bus.bus().position(id).expect("servo on the bus")
}

fn torque_off(bus: &SharedSim) -> bool {
    let b = bus.bus();
    [LOW, HIGH].iter().all(|&i| b.torque_on(i) == Some(false))
}

const PROTOTYPE: Roles = Roles {
    rotation: HIGH,
    tilt: LOW,
};

/// The let-go of a held jog, driven by what the bus shows, not by the
/// wall clock (#3138): a thread watches servo `id` and sets `stop` once
/// `ready` holds for its position, then after `after`. A hold's delay
/// starts only once its first jog has returned, so a let-go timed from
/// its own start raced a loaded runner. If `ready` never holds, it lets
/// go after a long wait, so a broken hold fails its test, never hangs.
fn let_go_when(
    bus: &SharedSim,
    id: u8,
    ready: impl Fn(u16) -> bool + Send + 'static,
    after: Duration,
) -> (Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let stop = Arc::new(AtomicBool::new(false));
    let later = Arc::clone(&stop);
    let bus = bus.clone();
    let let_go = std::thread::spawn(move || {
        let since = Instant::now();
        while !ready(position(&bus, id)) && since.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(after);
        later.store(true, Ordering::Relaxed);
    });
    (stop, let_go)
}

/// Counts in one tick of a held jog.
fn tick() -> u16 {
    crate::stand::geometry::counts_of(HOLD_TICK_DEG).round() as u16
}

/// Hugh 189 on #3219: each picture tapped gives its servo's role, and
/// with the way its counts went, its direction.
#[test]
fn which_motors_answers_give_each_servos_role_and_direction() {
    let p = scratch("answers");
    let (_bus, mut s) = set_up([2048, 2048], &p);
    let answer = |bus_id, way, saw| Answer { bus_id, way, saw };
    // The servo on 2 went up its counts and looked anticlockwise; the one
    // on 1 went down its counts and the clamp went away.
    s.keep_motors([
        answer(HIGH, 1, Saw::Anticlockwise),
        answer(LOW, -1, Saw::ClampAway),
    ])
    .unwrap();
    assert_eq!(s.kept_roles(), Some(PROTOTYPE));
    let k = StandStore::load_from(&p).unwrap().stands[0].clone();
    assert_eq!(k.rotation.direction, Some(Direction::Reversed));
    assert_eq!(k.tilt.direction, Some(Direction::Forward));
    // Taken the other way round, and the other ways.
    s.keep_motors([
        answer(LOW, 1, Saw::Clockwise),
        answer(HIGH, 1, Saw::ClampAway),
    ])
    .unwrap();
    let k = StandStore::load_from(&p).unwrap().stands[0].clone();
    assert_eq!((k.rotation.bus_id, k.tilt.bus_id), (LOW, HIGH));
    assert_eq!(k.rotation.direction, Some(Direction::Forward));
    assert_eq!(k.tilt.direction, Some(Direction::Reversed));
    // Two pictures of one role give no roles, and keep nothing new.
    assert!(s
        .keep_motors([
            answer(LOW, 1, Saw::Clockwise),
            answer(HIGH, 1, Saw::Anticlockwise),
        ])
        .is_err());
    assert_eq!(
        StandStore::load_from(&p).unwrap().stands[0].rotation.bus_id,
        LOW
    );
}

#[test]
fn a_direction_changed_forgets_the_limits_kept_under_the_old_one() {
    // Norm 227 on #3234: a stand set up before whose rotation now answers
    // the other way. Its old limits would leave the seam inside them, so
    // they go; the tilt, the same way as before, keeps its own.
    let p = scratch("flip");
    let (_bus, mut s) = set_up([2048, 2048], &p);
    let answer = |bus_id, way, saw| Answer { bus_id, way, saw };
    let toward = answer(HIGH, 1, Saw::ClampToward);
    s.keep_motors([answer(LOW, 1, Saw::Clockwise), toward])
        .unwrap();
    s.keep(|k| k.keep_limits(&StandLimits::REFERENCE)).unwrap();
    s.keep_motors([answer(LOW, 1, Saw::Anticlockwise), toward])
        .unwrap();
    let k = StandStore::load_from(&p).unwrap().stands[0].clone();
    assert_eq!(k.rotation.direction, Some(Direction::Reversed));
    assert_eq!(k.rotation.limits_deg, None);
    assert_eq!(k.tilt.limits_deg, Some(StandLimits::REFERENCE.tilt));
}

/// Vernon 329 on #3234: the tilt picked first, the rotation second,
/// still gives each servo its own role.
#[test]
fn which_motor_with_the_tilt_picked_first() {
    let p = scratch("tilt-first");
    let (_bus, mut s) = set_up([2048, 2048], &p);
    let answer = |bus_id, way, saw| Answer { bus_id, way, saw };
    s.keep_motors([
        answer(LOW, 1, Saw::ClampToward),
        answer(HIGH, 1, Saw::Clockwise),
    ])
    .unwrap();
    assert_eq!(s.kept_roles(), Some(PROTOTYPE));
}

/// Vernon 329 on #3234: a held − jog ticks the − way, further than its
/// first tap.
#[test]
fn a_held_jog_the_minus_way_ticks_that_way() {
    let p = scratch("hold-minus");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    let start = position(&bus, HIGH);
    let tap = crate::stand::geometry::counts_of(TAP_DEG).round() as u16;
    let (stop, let_go) = let_go_when(
        &bus,
        HIGH,
        move |at| at + tap + 2 * tick() < start,
        Duration::ZERO,
    );
    s.hold(Role::Rotation, -TAP_DEG, &stop).unwrap();
    let_go.join().unwrap();
    assert!(position(&bus, HIGH) + tap < start, "below the tap");
}

/// The pictures: two per role, each swinging its own way from 6 Down.
#[test]
fn which_motors_pictures_swing_each_way_of_each_role() {
    let roles: Vec<Role> = Saw::ALL.iter().map(|s| s.role()).collect();
    assert_eq!(
        roles,
        [Role::Rotation, Role::Rotation, Role::Tilt, Role::Tilt]
    );
    assert_eq!(Saw::Clockwise.pose().rotation_deg, PICTURE_SWING_DEG);
    assert_eq!(Saw::Anticlockwise.pose().rotation_deg, -PICTURE_SWING_DEG);
    assert_eq!(Saw::ClampToward.pose().tilt_deg, PICTURE_SWING_DEG);
    assert_eq!(Saw::ClampAway.pose().tilt_deg, -PICTURE_SWING_DEG);
    assert_eq!(Saw::ClampAway.pose().rotation_deg, 0.0);
}

#[test]
fn which_motor_turns_one_servo_out_and_back_one_way_with_the_torque_off() {
    let p = scratch("show");
    let (bus, mut s) = set_up([2048, 1000], &p);
    assert_eq!(s.show(HIGH), Ok(1), "up its counts");
    assert_eq!(position(&bus, HIGH), 1000, "back where it started");
    assert_eq!(position(&bus, LOW), 2048, "the other servo never moved");
    assert!(torque_off(&bus));
    // It went one way only: out up its counts, then back.
    let goals = goals(&bus, HIGH);
    assert!(goals.iter().any(|g| *g > 1000) && goals.iter().all(|g| *g >= 1000));
    assert!(s.show(7).is_err(), "only this stand's servos");
    // Up its counts would pass the seam: it goes down them, and says so.
    let p = scratch("show-seam");
    let (bus, mut s) = set_up([2048, 4090], &p);
    assert_eq!(s.show(HIGH), Ok(-1));
    assert_eq!(position(&bus, HIGH), 4090);
}

#[test]
fn a_jog_waits_for_the_roles_then_goes_the_way_the_user_sees() {
    let p = scratch("jog");
    let (bus, mut s) = set_up([2048, 2048], &p);
    assert!(s.jog(Role::Rotation, 5.0).is_err(), "Which Motor first");
    assert_eq!(position(&bus, HIGH), 2048, "nothing moved");
    s.keep_roles(PROTOTYPE).unwrap();
    assert_eq!(s.kept_roles(), Some(PROTOTYPE));
    // Not checked yet: rising counts are clockwise.
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    assert_eq!(position(&bus, HIGH), 2048 + 11);
    assert_eq!(position(&bus, LOW), 2048, "the tilt servo never moved");
    // A servo Which Motor found reversed jogs down its counts for the
    // same button.
    StandStore::update_at(&p, |st| {
        st.stands[0].tilt.direction = Some(Direction::Reversed);
        Ok(())
    })
    .unwrap();
    s.bench.reload(&p);
    assert!(s.jog(Role::Tilt, 1.0).unwrap());
    assert_eq!(position(&bus, LOW), 2048 - 11);
    assert!(torque_off(&bus));
}

#[test]
fn roles_kept_again_keep_each_servos_settings() {
    let p = scratch("swap");
    let (_bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    StandStore::update_at(&p, |st| {
        st.stands[0].tilt.zero = Some(100);
        Ok(())
    })
    .unwrap();
    let swapped = Roles {
        rotation: LOW,
        tilt: HIGH,
    };
    s.keep_roles(swapped).unwrap();
    let kept = StandStore::load_from(&p).unwrap().stands;
    assert_eq!(kept.len(), 1, "one stand, by its identity");
    assert_eq!(kept[0].rotation.bus_id, LOW);
    assert_eq!(
        kept[0].rotation.zero,
        Some(100),
        "the zero stays with its servo"
    );
    assert_eq!(kept[0].tilt.zero, None);
    assert!(s
        .keep_roles(Roles {
            rotation: LOW,
            tilt: 9
        })
        .is_err());
}

#[test]
fn match_keeps_where_each_servo_reads_as_its_zero() {
    let p = scratch("match");
    let (bus, mut s) = set_up([300, 3900], &p);
    assert!(s.matched().is_err(), "Which Motor first");
    s.keep_roles(PROTOTYPE).unwrap();
    s.jog(Role::Rotation, 1.0).unwrap();
    // The shaft counts Match finds each servo at.
    let shaft = |id: u8| (position(&bus, id) + bus.bus().offset(id).unwrap()) % 4096;
    let (rotation, tilt) = (shaft(HIGH), shaft(LOW));
    s.matched().unwrap();
    let kept = &StandStore::load_from(&p).unwrap().stands[0];
    // Match centres both servos' seams for the reference limits (Norm 216
    // on #3198): each zero names the shaft count it was matched at, and
    // reads now where the servo does.
    let zero_shaft =
        |zero: Option<u16>, id: u8| (zero.unwrap() + bus.bus().offset(id).unwrap()) % 4096;
    assert_eq!(zero_shaft(kept.rotation.zero, HIGH), rotation);
    assert_eq!(zero_shaft(kept.tilt.zero, LOW), tilt);
    assert_eq!(kept.rotation.zero, Some(position(&bus, HIGH)));
    assert_eq!(kept.tilt.zero, Some(position(&bus, LOW)));
    assert_eq!(kept.rotation.direction, Some(Direction::Forward));
    assert_eq!(kept.tilt.direction, Some(Direction::Forward));
    // A direction already checked stays.
    StandStore::update_at(&p, |st| {
        st.stands[0].tilt.direction = Some(Direction::Reversed);
        Ok(())
    })
    .unwrap();
    s.matched().unwrap();
    let kept = &StandStore::load_from(&p).unwrap().stands[0];
    assert_eq!(kept.tilt.direction, Some(Direction::Reversed));
}

/// Norm 258 on #3351: Set Up says whether it changed the stand from what
/// kept differing from what was kept before (Norm 258's ruling): the same
/// roles kept again, or a Match again at the pose just matched, changed
/// nothing, nor did a Set Up that only jogs and jogs back; a Match 1° from
/// the last changed it.
#[test]
fn set_up_changed_the_stand_only_where_it_kept_something() {
    let p = scratch("changed");
    let (bus, mut s) = set_up([300, 3900], &p);
    assert!(!s.changed(), "nothing kept yet");
    s.keep_roles(PROTOTYPE).unwrap();
    assert!(s.changed(), "Which Motor kept the roles");
    s.matched().unwrap();
    let first = StandStore::load_from(&p).unwrap().stands[0].clone();
    let reopened = |bus: &SharedSim| {
        let bench = Bench::over(
            ControllerInfo {
                port: "sim:1".into(),
                key: key(),
                product: None,
                usb_ids: None,
            },
            Controller::new(Box::new(bus.clone())),
            &p,
        );
        SetUp::on(bench, id(), p.clone())
    };
    // (a) Which Motor's roles kept again the same: nothing changed.
    drop(s);
    let mut s = reopened(&bus);
    s.keep_roles(PROTOTYPE).unwrap();
    assert!(!s.changed(), "the same roles");
    // (b) Matched again where it was just matched, no jog: nothing changed.
    s.matched().unwrap();
    assert!(!s.changed(), "Match at the same pose");
    assert_eq!(StandStore::load_from(&p).unwrap().stands[0], first);
    // Set Up opened again on the same stand: it jogs and jogs back.
    drop(s);
    let mut s = reopened(&bus);
    s.jog(Role::Rotation, 1.0).unwrap();
    s.jog(Role::Rotation, -1.0).unwrap();
    assert!(!s.changed(), "a jog keeps nothing");
    assert_eq!(StandStore::load_from(&p).unwrap().stands[0], first);
    // (c) Matched 1° (11 counts) from the first Match.
    s.jog(Role::Rotation, 1.0).unwrap();
    s.matched().unwrap();
    assert!(s.changed(), "Match kept new zeros");
}

/// Hugh 211 on #3625: Set Up says whether it sent a servo a move. Looking,
/// reading and keeping what is there send none; a jog does, and so does
/// Which Motor.
#[test]
fn set_up_moved_the_stand_once_it_sent_a_servo_a_move() {
    let p = scratch("moved");
    let (_bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.angles();
    s.outside("Stand A").unwrap();
    assert!(!s.moved(), "only read and kept");
    s.jog(Role::Rotation, 1.0).unwrap();
    assert!(s.moved(), "a jog");
    let (_bus, mut s) = set_up([2048, 2048], &scratch("moved-shown"));
    s.show(HIGH).unwrap();
    assert!(s.moved(), "Which Motor");
}

#[test]
fn a_short_press_makes_one_step() {
    let p = scratch("press");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    let stop = AtomicBool::new(true);
    s.hold(Role::Tilt, -1.0, &stop).unwrap();
    assert_eq!(position(&bus, LOW), 2048 - 11);
}

#[test]
fn a_held_jog_moves_on_until_let_go() {
    let p = scratch("hold");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    let tick = tick();
    // Let go once the bus shows two ticks past the 0.1° step: counted
    // ticks, not wall time (#3138).
    let (stop, let_go) = let_go_when(&bus, LOW, move |at| at > 2048 + 2 * tick, Duration::ZERO);
    s.hold(Role::Tilt, 0.1, &stop).unwrap();
    let_go.join().unwrap();
    let moved = position(&bus, LOW) - 2048;
    // One 0.1° step, then ticks of 1° until let go: a few ticks at most.
    assert!(moved > tick, "kept moving after the first step: {moved}");
    assert!(moved < 10 * tick, "stopped when let go: {moved}");
    assert!(torque_off(&bus));
}

#[test]
fn a_held_jog_stops_at_a_limit() {
    let p = scratch("limit");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    // Rotation set up with its high limit 2° away.
    StandStore::update_at(&p, |st| {
        let r = &mut st.stands[0].rotation;
        r.direction = Some(Direction::Forward);
        r.zero = Some(2048);
        r.limits_deg = Some([-150.0, 2.0]);
        Ok(())
    })
    .unwrap();
    s.bench.reload(&p);
    let stop = AtomicBool::new(false);
    s.hold(Role::Rotation, 1.0, &stop).unwrap();
    let at = position(&bus, HIGH);
    assert_eq!(at, 2048 + 23, "stopped at the limit, never past it");
}

/// #3822: pressed again at the limit it stopped at, it says why nothing
/// moves and which button goes back, for either servo and either way.
#[test]
fn a_jog_at_a_kept_limit_says_why() {
    let p = scratch("at-limit");
    for (role, high, words) in [
        (Role::Rotation, true, "The rotation goes no further this way: +2° is as far as it turns. Press Anticlockwise to go back."),
        (Role::Rotation, false, "The rotation goes no further this way: −2° is as far as it turns. Press Clockwise to go back."),
        (Role::Tilt, true, "The tilt goes no further this way: +2° is as far as it tilts. Press Clamp Away From You to go back."),
        (Role::Tilt, false, "The tilt goes no further this way: −2° is as far as it tilts. Press Clamp Toward You to go back."),
    ] {
        let (bus, mut s) = set_up([2048, 2048], &p);
        s.keep_roles(PROTOTYPE).unwrap();
        StandStore::update_at(&p, |st| {
            let stand = &mut st.stands[0];
            let servo = match role {
                Role::Rotation => &mut stand.rotation,
                Role::Tilt => &mut stand.tilt,
            };
            servo.direction = Some(Direction::Forward);
            servo.zero = Some(2048);
            servo.limits_deg = Some([-2.0, 2.0]);
            Ok(())
        })
        .unwrap();
        s.bench.reload(&p);
        let step = if high { 1.0 } else { -1.0 };
        let stop = AtomicBool::new(false);
        s.hold(role, step, &stop).unwrap();
        let id = if role == Role::Rotation { HIGH } else { LOW };
        let at = position(&bus, id);
        assert_ne!(at, 2048, "it got to its limit");
        assert_eq!(s.hold(role, step, &stop).unwrap_err(), words);
        assert_eq!(position(&bus, id), at, "nothing moved");
        // The button it names goes back.
        stop.store(true, Ordering::Relaxed);
        s.hold(role, -step, &stop).unwrap();
        assert_ne!(position(&bus, id), at);
    }
}

#[test]
fn a_held_jog_that_would_pass_the_seam_is_refused() {
    let p = scratch("seam");
    let (bus, mut s) = set_up([2048, 4090], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    let stop = AtomicBool::new(false);
    let e = s.hold(Role::Rotation, 1.0, &stop).unwrap_err();
    assert_eq!(
        e,
        "The rotation goes no further this way: past here the stand can't tell its angle. \
         Press Anticlockwise to go back."
    );
    assert!(position(&bus, HIGH) <= 4095);
    assert!(torque_off(&bus));
}

#[test]
fn the_drawn_pose_is_the_rest_pose() {
    let p = rest_pose();
    assert_eq!((p.tilt_deg, p.rotation_deg), (0.0, 0.0));
}

#[test]
fn motors_near_the_seam_turns_the_way_with_room_and_back() {
    // Vernon 241: within a few degrees of the seam, Motors still shows
    // what the servo does, the way that doesn't pass it.
    let p = scratch("show-seam");
    let (bus, mut s) = set_up([20, 4080], &p);
    s.show(LOW).unwrap();
    s.show(HIGH).unwrap();
    assert_eq!((position(&bus, LOW), position(&bus, HIGH)), (20, 4080));
    assert!(goals(&bus, LOW).iter().any(|g| *g > 20 && *g < 2048));
    assert!(goals(&bus, HIGH).iter().any(|g| *g < 4080 && *g > 2048));
    assert!(torque_off(&bus));
}

#[test]
fn another_stands_servo_on_the_same_bus_is_never_shown_or_kept() {
    let p = scratch("other");
    let servos = vec![
        SimServo::new(LOW, 2048),
        SimServo::new(HIGH, 2048),
        SimServo::new(3, 2048),
    ];
    let (bus, mut s) = set_up_on(servos, &p);
    assert!(s.show(3).is_err());
    let theirs = Roles {
        rotation: LOW,
        tilt: 3,
    };
    assert!(s.keep_roles(theirs).is_err());
    assert!(goals(&bus, 3).is_empty(), "servo 3 never moved");
    assert!(s.kept_roles().is_none(), "nothing kept");
}

#[test]
fn a_press_let_go_before_the_hold_delay_makes_one_step() {
    let p = scratch("delay");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    // Let go a quarter of the delay after the bus shows the first step,
    // which is when the hold's delay starts (#3138).
    let (stop, let_go) = let_go_when(&bus, LOW, |at| at != 2048, HOLD_DELAY / 4);
    s.hold(Role::Tilt, 1.0, &stop).unwrap();
    let_go.join().unwrap();
    assert_eq!(position(&bus, LOW), 2048 + 11, "one step, no ticks");
}

#[test]
fn a_held_jog_the_other_way_ticks_on_that_way() {
    let p = scratch("down");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    let tick = tick();
    // Let go once the bus shows two ticks below the first step (#3138).
    let (stop, let_go) = let_go_when(&bus, LOW, move |at| at < 2048 - 11 - tick, Duration::ZERO);
    s.hold(Role::Tilt, -1.0, &stop).unwrap();
    let_go.join().unwrap();
    assert!(position(&bus, LOW) < 2048 - 11, "on below the first step");
}

/// Norm 216 on plan #3198: no step recentres a servo, so before Match a
/// jog that would cross the encoder's seam is refused and moves nothing,
/// on either servo.
#[test]
fn before_match_a_jog_across_the_seam_is_refused_and_moves_nothing() {
    let p = scratch("first-seam");
    let (bus, mut s) = set_up([4, 4090], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    let sent = bus.bus().sent().len();
    // Before Match too, in words, naming the button back (Hugh 190 on
    // #3221).
    let e = s.jog(Role::Rotation, 1.0).unwrap_err();
    assert_eq!(
        e,
        "The rotation goes no further this way: past here the stand can't tell its angle. \
         Press Anticlockwise to go back."
    );
    let e = s.jog(Role::Tilt, -1.0).unwrap_err();
    assert_eq!(
        e,
        "The tilt goes no further this way: past here the stand can't tell its angle. Press \
         Clamp Toward You to go back."
    );
    assert_eq!(position(&bus, HIGH), 4090, "nothing moved");
    assert_eq!(position(&bus, LOW), 4, "nothing moved");
    let goals_sent = (bus.bus().sent()[sent..].iter())
        .filter(|p| p[4] == 0x03 && p[5] == 42)
        .count();
    assert_eq!(goals_sent, 0, "no goal sent");
}

/// #3222: a real servo can stop a count or two short of a small goal and
/// read as not moved. A held jog (a slow one was 0.2° a tick, about 2
/// counts; now one rate, 1°) still moves on until let go, before Match and after, on the servo that does
/// so here: it stops 2 counts short of every goal.
#[test]
fn a_held_jog_moves_on_a_servo_that_stops_short() {
    for matched in [false, true] {
        let p = scratch(&format!("short-{matched}"));
        let (bus, mut s) = set_up([2048, 2048], &p);
        s.keep_roles(PROTOTYPE).unwrap();
        if matched {
            s.matched().unwrap();
        }
        bus.bus().set_short(HIGH, 2);
        let start = position(&bus, HIGH);
        let (stop, let_go) = let_go_when(
            &bus,
            HIGH,
            move |at| at.abs_diff(start) > 40,
            Duration::ZERO,
        );
        s.hold(Role::Rotation, 0.1, &stop).unwrap();
        let_go.join().unwrap();
        let moved = position(&bus, HIGH).abs_diff(start);
        assert!(moved > 40, "matched {matched}: moved {moved} counts");
        assert!(torque_off(&bus));
    }
}

/// Norm 222 on #3221: the carry is capped, not the tick, so a held jog
/// still turns its whole tick each time (one rate since Vernon 329 on
/// #3234).
#[test]
fn a_held_jog_keeps_its_pace() {
    let p = scratch("fast-pace");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    let tick = tick();
    let start = position(&bus, HIGH);
    // Match's centring sends goals too: only the hold's are counted.
    let from = goals(&bus, HIGH).len();
    let (stop, let_go) = let_go_when(&bus, HIGH, move |at| at > start + 4 * tick, Duration::ZERO);
    s.hold(Role::Rotation, 0.1, &stop).unwrap();
    let_go.join().unwrap();
    let sent = goals(&bus, HIGH)[from..].to_vec();
    // Each move writes its goal where it stands first, then the goal: the
    // steps between goals that differ are the 0.1° press, then a whole
    // tick each.
    let steps: Vec<u16> = (sent.windows(2).map(|w| w[1].abs_diff(w[0])))
        .filter(|d| *d != 0)
        .collect();
    assert!(steps.len() >= 3, "{sent:?}");
    // A tick of 1° is 11.4 counts: each step is that, to the count.
    let exact = crate::stand::geometry::counts_of(HOLD_TICK_DEG);
    assert!(
        steps[1..]
            .iter()
            .all(|d| (f64::from(*d) - exact).abs() < 1.0),
        "{steps:?} for a tick of {exact}"
    );
}

/// Vernon 321 on #3221: what a held jog carries is capped. A servo that
/// stops 30 counts short of every goal (more than a tick and
/// HOLD_OWED_DEG) is never sent a goal further than a tick and the cap
/// from where it reads, so it can't lunge when it frees. Let go once the
/// bus shows 20 goals, not after a time: a slow runner fits fewer ticks
/// in one (macOS CI, #3226).
#[test]
fn a_held_jogs_carry_is_capped() {
    let p = scratch("carry-cap");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    bus.bus().set_short(HIGH, 30);
    // Match's centring sends goals too: only the hold's are counted.
    let from = goals(&bus, HIGH).len();
    let stop = Arc::new(AtomicBool::new(false));
    let later = Arc::clone(&stop);
    let watched = bus.clone();
    let let_go = std::thread::spawn(move || {
        let since = Instant::now();
        while goals(&watched, HIGH).len() < from + 20 && since.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(1));
        }
        later.store(true, Ordering::Relaxed);
    });
    s.hold(Role::Rotation, 0.1, &stop).unwrap();
    let_go.join().unwrap();
    let most = crate::stand::geometry::counts_of(HOLD_TICK_DEG + HOLD_OWED_DEG).ceil();
    // Each move writes its goal where the servo reads first, then the goal.
    let sent = goals(&bus, HIGH)[from..].to_vec();
    assert!(sent.len() >= 20, "{sent:?}");
    for pair in sent.chunks(2).filter(|c| c.len() == 2) {
        let ask = f64::from(pair[1].abs_diff(pair[0]));
        assert!(ask <= most, "a goal {ask} counts on, past {most}: {sent:?}");
    }
}

/// One tap of `step_deg` on the rotation: a press let go at once.
fn tap(s: &mut SetUp, step_deg: f64) {
    s.hold(Role::Rotation, step_deg, &AtomicBool::new(true))
        .unwrap();
}

/// Norm 253 on #3308 and #3319: on a servo that turns as asked, n 0.1°
/// taps turn n × 0.1° to within a count, for 10, 20 and 100 taps, so no
/// rounding drift builds up; one 1° or 10° tap turns its step.
#[test]
fn each_tap_step_turns_its_degrees() {
    let counts = crate::stand::geometry::counts_of;
    let runs = [(0.1, 10), (0.1, 20), (0.1, 100), (1.0, 1), (10.0, 1)];
    for (step, taps) in runs {
        let p = scratch(&format!("tap-{step}-{taps}"));
        let (bus, mut s) = set_up([2048, 2048], &p);
        s.keep_roles(PROTOTYPE).unwrap();
        let start = position(&bus, HIGH);
        for _ in 0..taps {
            tap(&mut s, step);
        }
        let turned = f64::from(position(&bus, HIGH).abs_diff(start));
        let want = counts(step * f64::from(taps));
        assert!(
            (turned - want).abs() <= 1.0,
            "{taps} taps of {step}°: {turned} counts for {want}"
        );
    }
}

/// Norm 253 on #3308 and #3319: a servo that stops a count or two short
/// of every goal still turns ten 0.1° taps most of 1°, as each tap carries
/// what the ones before didn't turn, at most HOLD_OWED_DEG; no tap asks
/// further than its step and that, and the taps turn no more in all than
/// they asked for.
#[test]
fn small_taps_carry_what_the_servo_did_not_turn() {
    let counts = crate::stand::geometry::counts_of;
    for short in [2, 1] {
        let p = scratch(&format!("tap-short-{short}"));
        let (bus, mut s) = set_up([2048, 2048], &p);
        s.keep_roles(PROTOTYPE).unwrap();
        bus.bus().set_short(HIGH, short);
        let start = position(&bus, HIGH);
        let from = goals(&bus, HIGH).len();
        for _ in 0..10 {
            tap(&mut s, 0.1);
        }
        let turned = position(&bus, HIGH).abs_diff(start);
        assert!(turned >= 8, "short {short}: turned {turned} counts");
        assert!(
            f64::from(turned) <= counts(1.0) + 1.0,
            "short {short}: turned {turned} counts"
        );
        let most = counts(0.1 + HOLD_OWED_DEG) + 1.0;
        // Each move writes its goal where the servo reads first, then the goal.
        let sent = goals(&bus, HIGH)[from..].to_vec();
        for pair in sent.chunks(2).filter(|c| c.len() == 2) {
            let ask = f64::from(pair[1].abs_diff(pair[0]));
            assert!(
                ask <= most,
                "short {short}: a tap asked {ask} counts, past {most}: {sent:?}"
            );
        }
    }
}

/// Norm 253 on #3319: before Match, a 10° tap that falls short and then
/// another 10° tap the same way: the second carries at most HOLD_OWED_DEG,
/// so it stays inside the most a servo not set up may jog, and moves.
#[test]
fn a_second_big_tap_after_a_short_one_is_not_refused() {
    let p = scratch("tap-big-short");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    // Short by about 8.8°, so the first tap leaves most of its 10° owed.
    bus.bus().set_short(HIGH, 100);
    tap(&mut s, 10.0);
    let before = position(&bus, HIGH);
    s.hold(Role::Rotation, 10.0, &AtomicBool::new(true))
        .expect("the second tap is not refused");
    assert_ne!(position(&bus, HIGH), before, "the second tap moved");
}

/// Norm 253 on #3308: what a tap didn't turn is dropped when the next
/// tap goes the other way, or is another size: that one asks for its own
/// step only.
#[test]
fn a_taps_carry_is_dropped_when_the_way_or_the_step_changes() {
    let one = crate::stand::geometry::counts_of(0.1).round() as u16;
    let ten = crate::stand::geometry::counts_of(1.0).round() as u16;
    for (next, want) in [(-0.1, one), (1.0, ten)] {
        let p = scratch(&format!("tap-drop-{next}"));
        let (bus, mut s) = set_up([2048, 2048], &p);
        s.keep_roles(PROTOTYPE).unwrap();
        bus.bus().set_short(HIGH, 1);
        tap(&mut s, 0.1);
        let from = goals(&bus, HIGH).len();
        tap(&mut s, next);
        let sent = goals(&bus, HIGH)[from..].to_vec();
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(
            sent[1].abs_diff(sent[0]),
            want,
            "after 0.1°, {next}°: {sent:?}"
        );
    }
}

/// The goals sent to servo `id` by `run`, as each move's step in counts.
fn asked(bus: &SharedSim, id: u8, run: impl FnOnce()) -> Vec<u16> {
    let from = goals(bus, id).len();
    run();
    // Each move writes its goal where the servo reads first, then the goal.
    (goals(bus, id)[from..].chunks(2))
        .filter(|c| c.len() == 2)
        .map(|c| c[1].abs_diff(c[0]))
        .collect()
}

/// Three 0.1° rotation taps on servo 2 (the rotation), stopping 2 counts
/// short, so each leaves a carry.
fn short_taps() -> (SharedSim, SetUp) {
    let p = scratch(&format!(
        "carry-{}",
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    bus.bus().set_short(HIGH, 2);
    for _ in 0..3 {
        tap(&mut s, 0.1);
    }
    (bus, s)
}

static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Vernon 373 on #3319: a tap's carry stays with its servo where the tap
/// left it. After Which Motor swaps the roles, after Match, on the other
/// role, and after a hold, the next 0.1° tap asks one count only.
#[test]
fn a_taps_carry_stays_with_its_servo_where_it_left_it() {
    let one = crate::stand::geometry::counts_of(0.1).round() as u16;
    // Which Motor answered again with the roles swapped.
    let (bus, mut s) = short_taps();
    s.keep_roles(Roles {
        rotation: LOW,
        tilt: HIGH,
    })
    .unwrap();
    assert_eq!(
        asked(&bus, LOW, || tap(&mut s, 0.1)),
        vec![one],
        "after the swap"
    );
    // Which Motor answered again the same way: the servo hasn't moved.
    let (bus, mut s) = short_taps();
    s.keep_roles(PROTOTYPE).unwrap();
    assert_eq!(
        asked(&bus, HIGH, || tap(&mut s, 0.1)),
        vec![one],
        "after the same roles"
    );
    // It Looks Like This.
    let (bus, mut s) = short_taps();
    s.matched().unwrap();
    assert_eq!(
        asked(&bus, HIGH, || tap(&mut s, 0.1)),
        vec![one],
        "after Match"
    );
    // The other role.
    let (bus, mut s) = short_taps();
    let tilt = asked(&bus, LOW, || {
        s.hold(Role::Tilt, 0.1, &AtomicBool::new(true)).unwrap()
    });
    assert_eq!(tilt, vec![one], "the tilt");
    // A hold.
    let (bus, mut s) = short_taps();
    let start = position(&bus, HIGH);
    let (stop, let_go) = let_go_when(
        &bus,
        HIGH,
        move |at| at > start + 2 * tick(),
        Duration::ZERO,
    );
    s.hold(Role::Rotation, 0.1, &stop).unwrap();
    let_go.join().unwrap();
    assert_eq!(
        asked(&bus, HIGH, || tap(&mut s, 0.1)),
        vec![one],
        "after a hold"
    );
}

/// Norm 253 on #3319: a tap's carry survives a servo settling a count
/// after its torque goes off, as the controller's own untouched rule takes
/// it, and is dropped by a hand turn past that.
#[test]
fn a_taps_carry_survives_a_settle_but_not_a_hand_turn() {
    let p = scratch("carry-settle");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    bus.bus().set_short(HIGH, 2);
    let start = position(&bus, HIGH);
    let mut settled: i32 = 0;
    for k in 0..10 {
        tap(&mut s, 0.1);
        // Settle a count against the taps' way, then with it, in turn.
        let by: i32 = if k % 2 == 0 { -1 } else { 1 };
        let at = i32::from(position(&bus, HIGH)) + by;
        assert!(bus.bus().turn_by_hand(HIGH, at as u16));
        settled += by;
    }
    let turned = i32::from(position(&bus, HIGH)) - i32::from(start) - settled;
    assert!(turned >= 7, "the taps turned {turned} counts");
    // A hand turn past LEFT_COUNTS between two taps drops the carry.
    let one = crate::stand::geometry::counts_of(0.1).round() as u16;
    tap(&mut s, 0.1);
    let past = position(&bus, HIGH) + crate::stand::controller::LEFT_COUNTS + 1;
    assert!(bus.bus().turn_by_hand(HIGH, past));
    assert_eq!(asked(&bus, HIGH, || tap(&mut s, 0.1)), vec![one]);
}

/// Norm 222 on #3221: a held jog's ticks carry what the servo didn't
/// turn, so on a servo that stops short by more than a tick's counts the
/// hold still turns it.
#[test]
fn a_held_jog_turns_a_servo_short_by_more_than_a_tick() {
    let p = scratch("hold-short-tick");
    let (bus, mut s) = set_up([2048, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    bus.bus().set_short(HIGH, tick() + 4);
    let start = position(&bus, HIGH);
    let (stop, let_go) = let_go_when(&bus, HIGH, move |at| at > start + 4, Duration::ZERO);
    s.hold(Role::Rotation, 0.1, &stop).unwrap();
    let_go.join().unwrap();
    let moved = position(&bus, HIGH).abs_diff(start);
    assert!(moved > 4, "moved {moved} counts");
}

/// A Set Up whose stand is kept with the tilt (bus ID 1) set up: zero on
/// count 2048, rising counts toward you, limits ±95°, and the tilt
/// sagging `sag` counts each time its torque goes off.
fn tilt_set_up(name: &str, at_deg: f64, sag: i16) -> (SharedSim, SetUp) {
    tilt_set_up_within(name, at_deg, sag, 95.0)
}

/// [`tilt_set_up`] with tilt limits ±`limit_deg`.
fn tilt_set_up_within(name: &str, at_deg: f64, sag: i16, limit_deg: f64) -> (SharedSim, SetUp) {
    let p = scratch(name);
    let at = (2048.0 + at_deg * 4096.0 / 360.0).round() as u16;
    let (bus, mut s) = set_up([at, 2048], &p);
    s.keep_roles(PROTOTYPE).unwrap();
    StandStore::update_at(&p, |st| {
        let t = &mut st.stands[0].tilt;
        t.direction = Some(Direction::Forward);
        t.zero = Some(2048);
        t.limits_deg = Some([-limit_deg, limit_deg]);
        Ok(())
    })
    .unwrap();
    s.bench.reload(&p);
    bus.bus().set_sag(LOW, sag, 0);
    (bus, s)
}

/// #3256, found on the bench: a tilt resting 4° under its 95° limit and
/// sagging a count toward it each time its torque goes off. Every one of
/// 100 wiggles goes the full 5° the way with room, and the tilt never
/// walks toward the limit (on main, each wiggle went the 4° left that
/// way, back to where that one started, and the sag added up).
#[test]
fn which_motor_near_a_limit_wiggles_in_full_and_does_not_creep() {
    let (bus, mut s) = tilt_set_up("near-limit", 91.0, 1);
    let start = position(&bus, LOW);
    let whole = crate::stand::geometry::counts_of(crate::stand::bench::WIGGLE_DEG).round() as u16;
    for n in 0..100 {
        let from = position(&bus, LOW);
        let before = goals(&bus, LOW).len();
        assert_eq!(s.show(LOW), Ok(-1), "wiggle {n}: down, the way with room");
        let sent = goals(&bus, LOW)[before..].to_vec();
        assert!(
            sent.iter().any(|g| from - g == whole),
            "wiggle {n} from {from}: the full 5° out, {sent:?}"
        );
        // The first goal sent is where it reads, so the torque going on
        // doesn't move it; every other is below.
        assert!(
            sent.iter().all(|g| *g <= from.max(start)),
            "wiggle {n}: never up, {sent:?}"
        );
        let at = position(&bus, LOW);
        assert!(
            at.abs_diff(start) <= 1,
            "wiggle {n}: crept from {start} to {at}"
        );
    }
    assert!(torque_off(&bus));
}

/// #3256: a wiggle that didn't move the servo is a fault, not a wiggle
/// shown, so Which Motor never sits there silently.
#[test]
fn which_motor_says_so_when_the_servo_did_not_move() {
    let (bus, mut s) = tilt_set_up("did-not-move", 0.0, 0);
    let at = position(&bus, LOW);
    bus.bus().set_short(LOW, 1000);
    let e = s.show(LOW).unwrap_err();
    assert_eq!(
        e,
        "the motor on bus ID 1 didn't get where it was sent, so the stand stopped with its \
         torque off. Check that nothing blocks the stand, then the controller cable, the tilt \
         cable and the controller's power, and press Move It Again"
    );
    assert!(!e.contains("count"), "no counts to a user: {e}");
    assert_eq!(position(&bus, LOW), at);
    assert!(torque_off(&bus));
}

/// A servo jogged since Which Motor last wiggled it starts a new home
/// where it is: the way back never drives it to where it was before.
#[test]
fn which_motor_after_a_jog_comes_back_to_where_it_now_is() {
    let (bus, mut s) = tilt_set_up("after-jog", 0.0, 0);
    s.show(LOW).unwrap();
    bus.bus().turn_by_hand(LOW, 2048 + 200);
    s.show(LOW).unwrap();
    assert_eq!(position(&bus, LOW), 2048 + 200);
}

/// Vernon 347 on #3257: a tilt in a 10° gap between its ±175° limits,
/// 3° past one, where one way passes the seam and the other is cut short
/// at the limit, wiggles the way that doesn't pass the seam, as far as
/// it goes, and back, as on main.
#[test]
fn which_motor_in_a_narrow_gap_wiggles_the_way_it_can() {
    let (bus, mut s) = tilt_set_up_within("narrow-gap", 178.0, 0, 175.0);
    let at = position(&bus, LOW);
    assert_eq!(at, 4073);
    assert_eq!(s.show(LOW), Ok(-1));
    // Down to the +175° limit (count 4039) and back.
    assert_eq!(goals(&bus, LOW), vec![4073, 4039, 4039, 4073]);
    assert_eq!(position(&bus, LOW), at);
    assert!(torque_off(&bus));
}

/// Vernon 347 on #3257: the way back must arrive too. A servo blocked on
/// its way back (its home 20 counts under where it now reads, a block
/// between) stops with the miss said in words, its torque off.
#[test]
fn which_motor_says_so_when_the_way_back_is_blocked() {
    let (bus, mut s) = tilt_set_up("back-blocked", 0.0, 0);
    s.show(LOW).unwrap();
    assert_eq!(position(&bus, LOW), 2048);
    bus.bus().turn_by_hand(LOW, 2068);
    bus.bus().set_block(LOW, Some(2062));
    let e = s.show(LOW).unwrap_err();
    assert!(
        e.starts_with("the motor on bus ID 1 didn't get where it was sent"),
        "{e}"
    );
    assert!(goals(&bus, LOW).contains(&2125), "the way out was made");
    assert_eq!(position(&bus, LOW), 2062);
    assert!(torque_off(&bus));
}

/// Vernon 347 on #3257: one servo's home is never another's. Servo 2,
/// shown after servo 1, comes back to where it was, not to servo 1's
/// home.
#[test]
fn which_motor_keeps_each_servos_home_apart() {
    let p = scratch("homes-apart");
    let (bus, mut s) = set_up([2048, 2060], &p);
    s.show(LOW).unwrap();
    s.show(HIGH).unwrap();
    assert_eq!(position(&bus, HIGH), 2060);
}

/// Vernon 347 on #3257: where neither way makes the whole 5°, the
/// longer way. A tilt at +0.5° between ±1° limits goes the 1.5° down to −1° and back, not the 0.5° up.
#[test]
fn which_motor_with_neither_way_whole_takes_the_longer() {
    let (bus, mut s) = tilt_set_up_within("longer-way", 0.5, 0, 1.0);
    let at = position(&bus, LOW);
    assert_eq!(s.show(LOW), Ok(-1));
    assert_eq!(goals(&bus, LOW), vec![at, 2037, 2037, at]);
    assert_eq!(position(&bus, LOW), at);
}
