//! `timegrapher stand`'s work on a simulated controller: moves stay
//! inside the limits and off the seam, refusals move nothing and say what
//! to do from where the servo reads, moves into a lying position rotate
//! first, and every move ends with the torque off.

use std::fs;
use std::path::PathBuf;

use super::*;
use crate::stand::feetech::sim::{Fault, SimBus, SimServo};
use crate::stand::feetech::{register, Bus, Torque};
use crate::stand::geometry::Direction;
use crate::stand::port::SharedSim;

const TILT: u8 = 1;
const ROTATION: u8 = 2;

fn key() -> ControllerKey {
    ControllerKey::Sim(1)
}

/// A servo set up with zero `zero`, rising counts the stand's way round,
/// and limits `low` to `high`.
fn servo(id: u8, zero: u16, low: f64, high: f64) -> store::ServoSettings {
    let mut s = store::ServoSettings::new(id);
    s.direction = Some(Direction::Forward);
    s.zero = Some(zero);
    s.limits_deg = Some([low, high]);
    s
}

/// The prototype set up: rotation on bus ID 2 and tilt on 1, both at 0°
/// on count 2048, so the seam (counts 4095 to 0, ±180°) is in each gap.
fn stand() -> StandSettings {
    let mut s = StandSettings::new(key(), ROTATION, TILT);
    s.rotation = servo(ROTATION, 2048, -150.0, 150.0);
    s.tilt = servo(TILT, 2048, -95.0, 95.0);
    s
}

/// The count at `deg` on a servo set up as [`stand`]'s.
fn count(deg: f64) -> u16 {
    (2048.0 + deg * 4096.0 / 360.0).round() as u16
}

fn sim(servos: &[(u8, u16)]) -> SharedSim {
    SharedSim::new(SimBus::new(
        servos
            .iter()
            .map(|&(id, at)| SimServo::new(id, at))
            .collect(),
    ))
}

fn bench(bus: &SharedSim, stands: Vec<StandSettings>, store: Option<PathBuf>) -> Bench {
    Bench {
        info: ControllerInfo {
            port: "sim:1".into(),
            key: key(),
            product: None,
            usb_ids: None,
        },
        ctl: Controller::new(Box::new(bus.clone())),
        stands,
        store,
        store_error: None,
    }
}

/// Every write sent, as (bus ID, address), in order.
fn writes(bus: &SharedSim) -> Vec<(u8, u8)> {
    bus.bus()
        .sent()
        .iter()
        .filter(|p| p[4] == 0x03)
        .map(|p| (p[2], p[5]))
        .collect()
}

/// The order the servos were first sent a goal.
fn goal_order(bus: &SharedSim) -> Vec<u8> {
    let mut order = Vec::new();
    for (id, addr) in writes(bus) {
        if addr == register::GOAL_POSITION && !order.contains(&id) {
            order.push(id);
        }
    }
    order
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-bench-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d.join(store::STORE_FILE)
}

#[test]
fn a_servo_not_set_up_jogs_along_its_counts_and_ends_with_the_torque_off() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, Vec::new(), None);
    let m = b.jog(ROTATION, 5.0).unwrap();
    // 5° is 56.9 counts.
    assert_eq!(bus.bus().position(ROTATION), Some(2105));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    assert_eq!(m.moves[0].to_raw, 2105);
    assert!(m.moves[0].angle_deg.is_none());
    // Rising counts go up, falling down.
    b.jog(ROTATION, -10.0).unwrap();
    assert_eq!(bus.bus().position(ROTATION), Some(1991));
}

#[test]
fn a_servo_not_set_up_jogs_at_most_one_large_step_and_never_across_the_seam() {
    let bus = sim(&[(ROTATION, 4050)]);
    let mut b = bench(&bus, Vec::new(), None);
    let big = b.jog(ROTATION, MAX_UNSET_JOG_DEG + 0.1).unwrap_err();
    assert!(big.contains("at most"), "{big}");
    let seam = b.jog(ROTATION, 5.0).unwrap_err();
    assert!(seam.contains("jog it the other way"), "{seam}");
    assert!(writes(&bus).is_empty(), "a refusal sends nothing");
    b.jog(ROTATION, -5.0).unwrap();
    assert_eq!(bus.bus().position(ROTATION), Some(3993));
}

#[test]
fn a_jog_from_the_gap_across_the_seam_says_which_way_back_not_set_up_first() {
    // Norm 164 on #3034: the rotation servo reads 170°, in the gap 20°
    // past its high limit (150°) and 40° short of its low one (-150°).
    // Up passes the seam at 180°.
    let bus = sim(&[(TILT, 2048), (ROTATION, count(170.0))]);
    let mut b = bench(&bus, vec![stand()], None);
    let e = b.jog(ROTATION, 15.0).unwrap_err();
    assert!(
        e.contains("jog it − (anticlockwise, as seen from the front), back to its clockwise limit at +150°"),
        "{e}"
    );
    // Each limit by its name in the stand vocabulary, never high or low.
    assert!(e.contains("20.0° past its clockwise limit"), "{e}");
    assert!(e.contains("40.0° short of its anticlockwise one"), "{e}");
    let read = b.read(&[ROTATION], false).unwrap().to_string();
    assert!(
        read.contains("20.0° past its clockwise limit, 40.0° short of its anticlockwise one"),
        "{read}"
    );
    assert!(!e.contains("set up its limits"), "{e}");
    assert!(writes(&bus).is_empty(), "a refusal sends nothing");
    // The other way stays in the gap and stops at the high limit.
    b.jog(ROTATION, -15.0).unwrap();
    let at = bus.bus().position(ROTATION).unwrap();
    assert!(at.abs_diff(count(155.0)) <= 1, "{at}");
    b.jog(ROTATION, -15.0).unwrap();
    assert_eq!(bus.bus().position(ROTATION), Some(count(150.0)));
}

#[test]
fn a_set_up_jog_stops_at_the_limit_and_reports_its_angle() {
    let bus = sim(&[(TILT, count(90.0)), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let m = b.jog(TILT, 15.0).unwrap();
    assert_eq!(bus.bus().position(TILT), Some(count(95.0)));
    let a = m.moves[0].angle_deg.unwrap();
    assert!((a - 95.0).abs() < 0.1, "{a}");
    assert_eq!(m.moves[0].role, Some("tilt"));
    // At the limit, a jog further out sends nothing.
    let before = writes(&bus).len();
    let m = b.jog(TILT, 5.0).unwrap();
    assert!(!m.moves[0].moved);
    assert_eq!(writes(&bus).len(), before);
}

#[test]
fn toward_a_lying_tilt_the_rotation_goes_first_and_back_the_tilt_does() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let to = Target::Angles {
        tilt_deg: Some(90.0),
        rotation_deg: Some(90.0),
    };
    b.move_to(to, None).unwrap();
    assert_eq!(goal_order(&bus), vec![ROTATION, TILT]);
    assert_eq!(bus.bus().position(TILT), Some(count(90.0)));
    assert_eq!(bus.bus().position(ROTATION), Some(count(90.0)));
    assert_eq!(bus.bus().torque_on(TILT), Some(false));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));

    let bus = sim(&[(TILT, count(90.0)), (ROTATION, count(90.0))]);
    let mut b = bench(&bus, vec![stand()], None);
    let back = Target::Angles {
        tilt_deg: Some(0.0),
        rotation_deg: Some(0.0),
    };
    b.move_to(back, None).unwrap();
    assert_eq!(goal_order(&bus), vec![TILT, ROTATION]);
    assert_eq!(bus.bus().position(TILT), Some(2048));
}

#[test]
fn a_move_by_position_name_reaches_its_angles() {
    // 3H: upright, the rotation that brings 3 to the top (S1's `ways`).
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let m = b.move_to(Target::Position("3H"), None).unwrap();
    assert_eq!(m.position, Some("3H"));
    let want = stand()
        .stand()
        .unwrap()
        .angles(crate::session::Position::H3)
        .unwrap();
    assert!(want.rotation_deg.abs() > 45.0, "{want:?}");
    let s = stand();
    let read = |role, id| match s
        .rotation
        .axis(Role::Rotation)
        .filter(|_| role == Role::Rotation)
        .or(s.tilt.axis(Role::Tilt))
        .unwrap()
        .reading(bus.bus().position(id).unwrap())
    {
        Reading::Inside { deg } => deg,
        r => panic!("{r:?}"),
    };
    assert!((read(Role::Rotation, ROTATION) - want.rotation_deg).abs() < 0.1);
    assert!((read(Role::Tilt, TILT) - want.tilt_deg).abs() < 0.1);
    let e = b.move_to(Target::Position("sideways"), None).unwrap_err();
    assert!(e.contains("not a position"), "{e}");
}

#[test]
fn a_move_with_a_servo_in_the_gap_moves_neither() {
    let bus = sim(&[(TILT, count(120.0)), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let to = Target::Angles {
        tilt_deg: Some(0.0),
        rotation_deg: Some(45.0),
    };
    let e = b.move_to(to, None).unwrap_err();
    assert!(
        e.contains("tilt servo (bus ID 1) is outside its limits"),
        "{e}"
    );
    // The way to jog first, then where it ends (Walter 200 on #3110).
    assert!(
        e.contains(
            "jog it − (the clamp away from you), back to its clamp-toward-you limit at +95°"
        ),
        "{e}"
    );
    assert!(writes(&bus).is_empty());
}

#[test]
fn a_move_across_a_seam_not_yet_in_the_gap_moves_neither() {
    // Norm 164's example: zero 100, limits ±150°, so the seam is at
    // -8.8°, inside the limits. From +60° to -60° crosses it.
    let mut s = stand();
    s.rotation = servo(ROTATION, 100, -150.0, 150.0);
    let at = |deg: f64| (100.0 + deg * 4096.0 / 360.0).round() as u16;
    let bus = sim(&[(TILT, 2048), (ROTATION, at(60.0))]);
    let mut b = bench(&bus, vec![s], None);
    let to = Target::Angles {
        tilt_deg: Some(10.0),
        rotation_deg: Some(-60.0),
    };
    let e = b.move_to(to, None).unwrap_err();
    assert!(e.contains("isn't in the gap between its limits yet"), "{e}");
    assert!(e.contains("bus ID 2"), "the rotation servo: {e}");
    assert!(writes(&bus).is_empty());
}

#[test]
fn a_move_needs_a_stand_set_up() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut half = stand();
    half.tilt.zero = None;
    let mut b = bench(&bus, vec![half], None);
    let e = b.move_to(Target::Position("DU"), None).unwrap_err();
    assert!(e.contains("is set up"), "{e}");
    assert!(writes(&bus).is_empty());
}

#[test]
fn reading_names_each_servo_role_and_where_it_is() {
    let bus = sim(&[(TILT, count(120.0)), (ROTATION, count(30.0)), (7, 100)]);
    let mut b = bench(&bus, vec![stand()], None);
    let r = b.read(&[], false).unwrap();
    let ids: Vec<u8> = r.servos.iter().map(|s| s.bus_id).collect();
    assert_eq!(ids, vec![TILT, ROTATION, 7]);
    let tilt = &r.servos[0];
    assert_eq!(tilt.role, Some("tilt"));
    assert!(tilt.angle_deg.is_none());
    let o = tilt.outside.unwrap();
    assert!((o.past_high_deg - 25.0).abs() < 0.1, "{o:?}");
    let rot = &r.servos[1];
    assert!((rot.angle_deg.unwrap() - 30.0).abs() < 0.1);
    assert!(!rot.torque_on);
    let other = &r.servos[2];
    assert_eq!((other.role, other.raw, other.set_up), (None, 100, false));
    assert!(writes(&bus).is_empty(), "reading moves nothing");
    let e = b.read(&[9], false).unwrap_err();
    assert!(e.contains("no servo answers to bus ID 9"), "{e}");
}

#[test]
fn release_switches_off_a_servo_another_command_left_holding() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut other = Bus::new(bus.clone());
    other.set_torque(ROTATION, Torque::On).unwrap();
    let mut b = bench(&bus, Vec::new(), None);
    let r = b.release(&[], false).unwrap();
    assert_eq!(r.released, vec![TILT, ROTATION]);
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
}

#[test]
fn a_new_bus_id_follows_the_servo_into_its_stands_settings() {
    let p = scratch("rename");
    StandStore::update_at(&p, |s| {
        s.set(stand());
        Ok(())
    })
    .unwrap();
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048), (3, 2048)]);
    let mut b = bench(&bus, vec![stand()], Some(p.clone()));
    let r = b.set_bus_id(ROTATION, 5).unwrap();
    assert!(r.store_updated);
    let kept = StandStore::load_from(&p).unwrap();
    assert_eq!(kept.stands[0].rotation.bus_id, 5);
    assert_eq!(kept.stands[0].rotation.zero, Some(2048), "settings kept");
    assert_eq!(bus.bus().position(5), Some(2048));
    // A servo in no stand gets an ID without touching the store.
    let r = b.set_bus_id(3, 4).unwrap();
    assert!(!r.store_updated);
    assert_eq!(StandStore::load_from(&p).unwrap(), kept);
    // An ID a stand already has is refused before the servo is written.
    let e = b.set_bus_id(4, TILT).unwrap_err();
    assert!(e.contains("already has a servo on bus ID 1"), "{e}");
    assert_eq!(bus.bus().position(4), Some(2048));
    let _ = fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_wiggle_turns_a_few_degrees_and_ends_where_it_started() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let m = b.wiggle(None, 2).unwrap();
    assert_eq!(m.wiggles, 2);
    // With no ID given, the stand's rotation servo.
    assert_eq!(m.moves[0].bus_id, ROTATION);
    assert_eq!(m.moves[0].goal_raw, count(WIGGLE_DEG));
    assert_eq!(bus.bus().position(ROTATION), Some(2048));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    assert!(!writes(&bus).iter().any(|&(id, _)| id == TILT));
}

/// A wiggle says when each move was, there and back of every wiggle, in
/// order, with a pause between wiggles: Find listens for them (#3030,
/// S6b).
#[test]
fn a_wiggle_says_when_each_move_was() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let m = b.wiggle(None, 3).unwrap();
    let legs = m.legs();
    assert_eq!(legs.len(), 6);
    for l in legs {
        assert!(l.start < l.end, "{l:?}");
    }
    for (k, w) in legs.windows(2).enumerate() {
        assert!(w[0].end <= w[1].start, "{legs:?}");
        if k % 2 == 1 {
            assert!(w[1].start > w[0].end, "{legs:?}");
        }
    }
}

#[test]
fn a_wiggle_at_a_limit_or_by_the_seam_goes_the_other_way() {
    let bus = sim(&[(TILT, 2048), (ROTATION, count(150.0))]);
    let mut b = bench(&bus, vec![stand()], None);
    let m = b.wiggle(Some(ROTATION), 1).unwrap();
    assert_eq!(m.moves[0].goal_raw, count(145.0));
    assert_eq!(bus.bus().position(ROTATION), Some(count(150.0)));

    let bus = sim(&[(ROTATION, 4090)]);
    let mut b = bench(&bus, Vec::new(), None);
    let m = b.wiggle(Some(ROTATION), 1).unwrap();
    assert_eq!(m.moves[0].goal_raw, 4090 - 57);
    assert_eq!(bus.bus().position(ROTATION), Some(4090));
}

#[test]
fn a_controller_is_named_by_its_port_or_its_serial_number() {
    let info = |port: &str, key| ControllerInfo {
        port: port.into(),
        key,
        product: None,
        usb_ids: None,
    };
    let a = info("/dev/ttyACM0", ControllerKey::Serial("5A7B".into()));
    let b = info("/dev/ttyUSB0", ControllerKey::Port("/dev/ttyUSB0".into()));
    let both = [a.clone(), b.clone()];
    assert_eq!(pick(&both, Some("5A7B")).unwrap(), a);
    assert_eq!(pick(&both, Some("/dev/ttyUSB0")).unwrap(), b);
    assert!(pick(&both, None).unwrap_err().contains("--controller"));
    assert_eq!(pick(std::slice::from_ref(&b), None).unwrap(), b);
    assert!(pick(&[], None).is_err());
    assert!(pick(&both, Some("COM9"))
        .unwrap_err()
        .contains("/dev/ttyACM0"));
}

#[test]
fn a_board_without_a_serial_number_says_so() {
    let row = ControllerRow::new(
        &ControllerInfo {
            port: "/dev/ttyUSB0".into(),
            key: ControllerKey::Port("/dev/ttyUSB0".into()),
            product: Some("USB Single Serial".into()),
            usb_ids: Some((0x1a86, 0x55d3)),
        },
        &StandStore::default(),
    );
    assert_eq!(row.serial_number, None);
    assert_eq!(row.known_by, "port");
    let text = row.to_string();
    assert!(text.contains("reports no USB serial number"), "{text}");
    assert!(text.contains("(1a86:55d3)"), "{text}");
}

#[test]
fn with_its_settings_unreadable_a_stand_still_releases_and_reads_but_moves_nothing() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut other = Bus::new(bus.clone());
    other.set_torque(ROTATION, Torque::On).unwrap();
    let mut b = bench(&bus, Vec::new(), None);
    b.store_error = Some("stands.json: EOF while parsing".into());
    let r = b.release(&[], false).unwrap();
    assert_eq!(r.released, vec![TILT, ROTATION]);
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    let read = b.read(&[], false).unwrap();
    assert_eq!(read.servos.len(), 2);
    assert!(read.store_error.is_some());
    let before = writes(&bus).len();
    for e in [
        b.jog(TILT, 1.0).unwrap_err(),
        b.move_to(Target::Position("6D"), None).unwrap_err(),
        b.wiggle(Some(TILT), 1).unwrap_err(),
    ] {
        assert!(e.contains("can't read the stands' settings"), "{e}");
        assert!(e.contains("stand release"), "{e}");
    }
    let e = b.set_bus_id(TILT, 7).unwrap_err();
    assert!(e.contains("couldn't be checked or kept in step"), "{e}");
    assert!(!e.contains("move"), "a bus ID change moves nothing: {e}");
    assert_eq!(writes(&bus).len(), before, "nothing written to a servo");
}

#[test]
fn a_move_of_one_angle_with_the_other_servo_in_the_gap_moves_neither() {
    // Tilt at 120°, 25° into its gap; rotation at 0.
    let bus = sim(&[(TILT, count(120.0)), (ROTATION, count(0.0))]);
    let mut b = bench(&bus, vec![stand()], None);
    let e = b
        .move_to(
            Target::Angles {
                tilt_deg: None,
                rotation_deg: Some(90.0),
            },
            None,
        )
        .unwrap_err();
    assert!(e.contains("outside its limits"), "{e}");
    assert!(writes(&bus).is_empty());
    // Rotation at 170°, in its gap; tilt at 0.
    let bus = sim(&[(TILT, count(0.0)), (ROTATION, count(170.0))]);
    let mut b = bench(&bus, vec![stand()], None);
    let e = b
        .move_to(
            Target::Angles {
                tilt_deg: Some(30.0),
                rotation_deg: None,
            },
            None,
        )
        .unwrap_err();
    assert!(e.contains("outside its limits"), "{e}");
    assert!(writes(&bus).is_empty());
}

/// The text names the position in the names it was typed in (stand
/// vocabulary, section 4; Max 139 on #3098): `move 3D` says "3 Down",
/// never Witschi's 9H; `move CD` keeps the Crown label. The JSON
/// keeps the code.
#[test]
fn a_move_to_a_position_names_it_as_it_was_typed() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let m = b.move_to(Target::Position("3D"), None).unwrap();
    let text = m.to_string();
    assert!(text.contains("To 3 Down:"), "{text}");
    assert!(!text.contains("9H"), "{text}");
    assert_eq!(m.position, Some("9H"));
    let m = b.move_to(Target::Position("CD"), None).unwrap();
    let text = m.to_string();
    assert!(
        text.contains(&format!("To {}:", Position::H9.display_label())),
        "{text}"
    );
    // A refusal names it the same way: limits ±150° miss 12 Down.
    let e = b.move_to(Target::Position("12D"), None).unwrap_err();
    assert!(e.contains("don't reach 12 Down:"), "{e}");
    assert!(!e.contains("6H"), "{e}");
    // The angle is the one nearer the limits: 9 Down's −90° is 30° short
    // of the low one, where +270° is 120° past the high one (#3111).
    let mut short = stand();
    short.rotation.limits_deg = Some([-60.0, 150.0]);
    let mut b = bench(&bus, vec![short], None);
    let e = b.move_to(Target::Position("9D"), None).unwrap_err();
    assert!(
        e.contains("needs -90.0°, outside its limits -60.0° to 150.0°"),
        "{e}"
    );
}

#[test]
fn a_servo_not_set_up_refuses_a_large_step_down_too_and_a_jog_ending_on_count_4096() {
    let bus = sim(&[(ROTATION, 2048)]);
    let mut b = bench(&bus, Vec::new(), None);
    let big = b.jog(ROTATION, -(MAX_UNSET_JOG_DEG + 0.1)).unwrap_err();
    assert!(big.contains("at most"), "{big}");
    // 5° is 57 counts: from 4039 that ends exactly on 4096, past the seam.
    assert!(geometry::raw_move(4039, 57).crosses_seam);
    assert!(!geometry::raw_move(4038, 57).crosses_seam);
    assert!(!geometry::raw_move(57, -57).crosses_seam);
    assert!(geometry::raw_move(57, -58).crosses_seam);
    let bus = sim(&[(ROTATION, 4039)]);
    let mut b = bench(&bus, Vec::new(), None);
    let seam = b.jog(ROTATION, 5.0).unwrap_err();
    assert!(seam.contains("seam"), "{seam}");
    assert!(writes(&bus).is_empty(), "a refusal sends nothing");
}

#[test]
fn with_two_stands_on_one_controller_id_picks_the_stand_to_move() {
    let mut other = StandSettings::new(key(), 4, 3);
    other.rotation = servo(4, 2048, -150.0, 150.0);
    other.tilt = servo(3, 2048, -95.0, 95.0);
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048), (3, 2048), (4, 2048)]);
    let mut b = bench(&bus, vec![stand(), other], None);
    let e = b.move_to(Target::Position("3D"), None).unwrap_err();
    assert!(e.contains("several stands"), "{e}");
    b.move_to(Target::Position("3D"), Some(3)).unwrap();
    assert_eq!(bus.bus().position(4), Some(count(90.0)));
    assert!(writes(&bus).iter().all(|&(id, _)| id == 3 || id == 4));
}

/// `stand move` with no `--id` turns the one stand that is set up beside
/// one with its tilt's seam inside its limits (Vernon 416 on #3827).
#[test]
fn stand_move_turns_the_one_stand_set_up_of_two_on_a_controller() {
    let mut other = StandSettings::new(key(), 4, 3);
    other.rotation = servo(4, 2048, -150.0, 150.0);
    other.tilt = servo(3, 1024, -95.0, 95.0);
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048), (3, 2048), (4, 2048)]);
    let mut b = bench(&bus, vec![stand(), other], None);
    b.move_set_up(Target::Position("3D"), None).unwrap();
    assert_eq!(bus.bus().position(ROTATION), Some(count(90.0)));
    assert!(writes(&bus)
        .iter()
        .all(|&(id, _)| id == TILT || id == ROTATION));
}

#[test]
fn list_says_a_stand_without_its_zero_is_not_set_up() {
    let mut s = stand();
    s.tilt.zero = None;
    let mut store = StandStore::default();
    store.set(s);
    store.set({
        let mut t = stand();
        t.controller = ControllerKey::Sim(2);
        t
    });
    let row = |n| {
        ControllerRow::new(
            &ControllerInfo {
                port: format!("sim:{n}"),
                key: ControllerKey::Sim(n),
                product: None,
                usb_ids: None,
            },
            &store,
        )
    };
    assert!(!row(1).stands[0].set_up);
    assert!(row(2).stands[0].set_up);
}

#[test]
fn a_servo_given_a_new_bus_id_is_still_released_by_it() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, Vec::new(), None);
    b.jog(ROTATION, 5.0).unwrap();
    b.set_bus_id(ROTATION, 5).unwrap();
    Bus::new(bus.clone()).set_torque(5, Torque::On).unwrap();
    b.ctl.release().unwrap();
    assert_eq!(bus.bus().torque_on(5), Some(false));
}

#[test]
fn a_new_bus_id_changes_only_the_stand_on_this_controller() {
    let p = scratch("rename-other");
    let mut elsewhere = stand();
    elsewhere.controller = ControllerKey::Sim(2);
    StandStore::update_at(&p, |s| {
        s.set(elsewhere.clone());
        s.set(stand());
        Ok(())
    })
    .unwrap();
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], Some(p.clone()));
    assert!(b.set_bus_id(ROTATION, 5).unwrap().store_updated);
    let kept = StandStore::load_from(&p).unwrap();
    let on = |k: ControllerKey| kept.stands.iter().find(|s| s.controller == k).unwrap();
    assert_eq!(on(ControllerKey::Sim(1)).rotation.bus_id, 5);
    assert_eq!(on(ControllerKey::Sim(2)).rotation.bus_id, ROTATION);
    let _ = fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn from_the_gap_a_move_names_the_limit_whose_way_misses_the_seam() {
    // Vernon 237: zero 2332 puts the seam at +155°, so a rotation reading
    // 160° is 10° past its high limit, but the way back to it passes the
    // seam; the way to its low limit (50° on) doesn't.
    let mut s = stand();
    s.rotation = servo(ROTATION, 2332, -150.0, 150.0);
    let at = (2332 + (160.0_f64 * 4096.0 / 360.0).round() as u16) % 4096;
    let bus = sim(&[(TILT, 2048), (ROTATION, at)]);
    let mut b = bench(&bus, vec![s], None);
    let e = b.move_to(Target::Position("6D"), None).unwrap_err();
    assert!(
        e.contains("jog it + (clockwise, as seen from the front), back to its anticlockwise limit at −150°"),
        "{e}"
    );
    let e = b.wiggle(Some(ROTATION), 1).unwrap_err();
    assert!(
        e.contains("jog it + (clockwise, as seen from the front), back to its anticlockwise limit at −150°"),
        "{e}"
    );
    assert!(writes(&bus).is_empty(), "a refusal sends nothing");
    // And that way the jog goes.
    b.jog(ROTATION, 50.0).unwrap();
    assert_eq!(
        b.read(&[ROTATION], false).unwrap().servos[0]
            .angle_deg
            .map(f64::round),
        Some(-150.0)
    );
}

#[test]
fn from_the_gap_below_a_move_names_the_high_limit_when_low_is_past_the_seam() {
    // The mirror of the test above: zero 1764 puts the seam at -155°, so
    // a rotation reading -160° is 10° short of its low limit, but the way
    // to it passes the seam; the way to its high limit doesn't.
    let mut s = stand();
    s.rotation = servo(ROTATION, 1764, -150.0, 150.0);
    let at = (4096 + 1764 - (160.0_f64 * 4096.0 / 360.0).round() as u16) % 4096;
    let bus = sim(&[(TILT, 2048), (ROTATION, at)]);
    let mut b = bench(&bus, vec![s], None);
    let e = b.move_to(Target::Position("6D"), None).unwrap_err();
    assert!(
        e.contains("jog it − (anticlockwise, as seen from the front), back to its clockwise limit at +150°"),
        "{e}"
    );
    assert!(writes(&bus).is_empty(), "a refusal sends nothing");
    b.jog(ROTATION, -50.0).unwrap();
    assert_eq!(
        b.read(&[ROTATION], false).unwrap().servos[0]
            .angle_deg
            .map(f64::round),
        Some(150.0)
    );
}

/// Every goal sent, as (bus ID, goal count), in order: the goal written
/// as present before torque on, then the goal itself.
fn goals(bus: &SharedSim) -> Vec<(u8, u16)> {
    bus.bus()
        .sent()
        .iter()
        .filter(|p| p[4] == 0x03 && p[5] == register::GOAL_POSITION)
        .map(|p| (p[2], u16::from_le_bytes([p[6], p[7]])))
        .collect()
}

#[test]
fn from_one_lying_way_to_the_other_the_tilt_comes_level_first() {
    // Norm 169: a tilt that reaches one side only (-5° to +95°) takes DD
    // the 9 Down way (tilt +90, rotation -90). From DU (tilt +90, rotation
    // +90), the rotation must turn only with the tilt level.
    let mut s = stand();
    s.tilt = servo(TILT, 2048, -5.0, 95.0);
    s.rotation = servo(ROTATION, 2048, -170.0, 170.0);
    let bus = sim(&[(TILT, count(90.0)), (ROTATION, count(90.0))]);
    let mut b = bench(&bus, vec![s], None);
    let m = b.move_to(Target::Position("DD"), None).unwrap();
    let made: Vec<(u8, u16)> = m.moves.iter().map(|r| (r.bus_id, r.goal_raw)).collect();
    assert_eq!(
        made,
        vec![(TILT, 2048), (ROTATION, count(-90.0)), (TILT, count(90.0))]
    );
    // On the bus: no rotation goal before the tilt has gone to 2048.
    let sent = goals(&bus);
    let first_rot = sent.iter().position(|&(id, _)| id == ROTATION).unwrap();
    assert!(sent[..first_rot].contains(&(TILT, 2048)), "{sent:?}");
    assert!(
        sent[..first_rot]
            .iter()
            .all(|&(id, g)| id == TILT && (g == 2048 || g == count(90.0))),
        "{sent:?}"
    );
    assert_eq!(bus.bus().position(TILT), Some(count(90.0)));
    assert_eq!(bus.bus().position(ROTATION), Some(count(-90.0)));
}

#[test]
fn between_two_tilted_angles_the_rotation_turns_level() {
    let bus = sim(&[(TILT, count(30.0)), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let to = Target::Angles {
        tilt_deg: Some(40.0),
        rotation_deg: Some(60.0),
    };
    let m = b.move_to(to, None).unwrap();
    let made: Vec<(u8, u16)> = m.moves.iter().map(|r| (r.bus_id, r.goal_raw)).collect();
    assert_eq!(
        made,
        vec![(TILT, 2048), (ROTATION, count(60.0)), (TILT, count(40.0))]
    );
}

#[test]
fn a_move_whose_last_tilt_is_out_of_reach_moves_nothing_first() {
    // Vernon 237 (O4): the level tilt and the rotation could be made, but
    // the tilt's own angle can't; every leg is planned before any is made.
    let bus = sim(&[(TILT, count(30.0)), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let to = Target::Angles {
        tilt_deg: Some(120.0),
        rotation_deg: Some(45.0),
    };
    let e = b.move_to(to, None).unwrap_err();
    assert!(e.contains("outside the tilt servo's limits"), "{e}");
    assert!(writes(&bus).is_empty(), "a refusal sends nothing");
}

#[test]
fn a_move_reports_the_legs_it_did_not_drive_as_not_moved() {
    // Vernon 237 (O9): 6 Down to 3 Down turns the rotation; the tilt, already at
    // 0, is there both times.
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let m = b.move_to(Target::Position("3D"), None).unwrap();
    let moved: Vec<(u8, bool)> = m.moves.iter().map(|r| (r.bus_id, r.moved)).collect();
    assert_eq!(moved, vec![(TILT, false), (ROTATION, true), (TILT, false)]);
    // The text leaves the legs not driven out when another servo moved.
    let text = m.to_string();
    assert!(!text.contains("Bus ID 1"), "{text}");
    assert!(text.contains("Bus ID 2"), "{text}");
    // With nothing driven at all, every leg says so.
    let m = b.move_to(Target::Position("3D"), None).unwrap();
    assert!(m.moves.iter().all(|r| !r.moved));
    let text = m.to_string();
    assert!(text.contains("nothing to move"), "{text}");
}

/// A tilt that sags once limp (#3059) doesn't creep a few counts each
/// wiggle: every way back aims at the count it started on, and the text
/// says where it rests.
#[test]
fn a_wiggle_aims_back_at_its_start_and_says_where_it_rests() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    bus.bus().set_sag(TILT, -10, 0);
    let mut b = bench(&bus, vec![stand()], None);
    let m = b.wiggle(Some(TILT), 3).unwrap();
    // Three wiggles, each resting 10 counts low: 2038, not 2018.
    assert_eq!(bus.bus().position(TILT), Some(2038));
    assert_eq!(m.moves.last().unwrap().goal_raw, 2048);
    let text = m.to_string();
    assert!(
        text.contains(
            "Wiggled 3 times, ending on count 2038, 10 counts from where it started (2048):"
        ),
        "{text}"
    );
    // Without a sag it ends where it started, and says so.
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    let text = b.wiggle(Some(TILT), 1).unwrap().to_string();
    assert!(
        text.contains("Wiggled 1 time, ending where it started, count 2048:"),
        "{text}"
    );
}

/// `stand read` with the torque read's reply lost once: the reading and
/// the torque are as without the fault (#3059).
#[test]
fn a_read_survives_one_lost_reply_to_its_torque_read() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 1234)]);
    let mut other = Bus::new(bus.clone());
    other.set_torque(ROTATION, Torque::On).unwrap();
    let mut b = bench(&bus, Vec::new(), None);
    // The ping and the two block reads answer; the torque read's is lost.
    bus.bus().queue_fault(Fault::Noise(vec![]));
    bus.bus().queue_fault(Fault::Noise(vec![]));
    bus.bus().queue_fault(Fault::Noise(vec![]));
    bus.bus().queue_fault(Fault::Drop);
    let r = b.read(&[ROTATION], false).unwrap();
    assert_eq!((r.servos[0].raw, r.servos[0].torque_on), (1234, true));
}

/// A lost reply to a block read is asked again (#3059's retry rule): the
/// read gives the same count and values as with no loss, not a refusal
/// (Vernon 386 on #3350).
#[test]
fn a_read_survives_one_lost_reply_to_a_block_read() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 1234)]);
    let mut b = bench(&bus, Vec::new(), None);
    let clean = b.read(&[ROTATION], false).unwrap();
    for skipped in 0..2 {
        // The ping answers, then any block reads before the lost one.
        for _ in 0..=skipped {
            bus.bus().queue_fault(Fault::Noise(vec![]));
        }
        bus.bus().queue_fault(Fault::Drop);
        let r = b.read(&[ROTATION], false).unwrap();
        assert_eq!(r, clean, "lost reply to block read {}", skipped + 1);
        assert_eq!((r.servos[0].raw, r.servos[0].voltage_v), (1234, 7.4));
    }
}

/// A move to a position goes at the turn speed, a jog and a wiggle at
/// the servo's top speed (#3061): Set Up's steps keep their own pace.
/// 30°/s is 7 steps of 50 counts/s in the simulated servo's unit.
#[test]
fn a_move_goes_at_the_turn_speed_and_a_jog_or_wiggle_at_the_top() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![stand()], None);
    b.move_to(Target::Position("3H"), None).unwrap();
    assert_eq!(bus.bus().last_speed(ROTATION), Some(7));
    b.jog(ROTATION, 5.0).unwrap();
    assert_eq!(bus.bus().last_speed(ROTATION), Some(0));
    b.move_to(Target::Position("DU"), None).unwrap();
    assert_eq!(bus.bus().last_speed(ROTATION), Some(7));
    b.wiggle(None, 1).unwrap();
    assert_eq!(bus.bus().last_speed(ROTATION), Some(0));
    // A nudge and a free step after a turn: every speed they write is the
    // top (Vernon 261).
    let speeds_after = |bus: &SharedSim, from: usize| -> Vec<Vec<u8>> {
        bus.bus().sent()[from..]
            .iter()
            .filter(|p| p[4] == 0x03 && p[5] == register::GOAL_SPEED)
            .map(|p| p[6..p.len() - 1].to_vec())
            .collect()
    };
    b.move_to(Target::Position("3H"), None).unwrap();
    let from = bus.bus().sent().len();
    let (m, way) = b.nudge(ROTATION, None).unwrap();
    assert_eq!(m.moves.len(), 2, "out and back");
    assert_eq!(way, 1, "the way its counts rise");
    let speeds = speeds_after(&bus, from);
    assert_eq!(speeds.len(), 2, "{speeds:?}");
    assert!(speeds.iter().all(|s| s == &[0, 0]), "{speeds:?}");
    let p = scratch("free-step-speed");
    StandStore::update_at(&p, |s| {
        s.set(stand());
        Ok(())
    })
    .unwrap();
    b.reload(&p);
    b.store = Some(p);
    b.move_to(Target::Position("DU"), None).unwrap();
    let from = bus.bus().sent().len();
    b.free_step(ROTATION, 20).unwrap();
    assert_eq!(speeds_after(&bus, from), vec![vec![0, 0]]);
}

/// Walter 200 on #3110: a tilt turned by hand to +10°, under its
/// clamp-away-from-you limit at +20°, is told to jog the clamp toward
/// you, the way that brings it back, before the limit is named.
#[test]
fn from_below_the_low_limit_the_way_back_is_named_before_the_limit() {
    let mut s = stand();
    s.tilt = servo(TILT, 2048, 20.0, 100.0);
    let bus = sim(&[(TILT, count(10.0)), (ROTATION, 2048)]);
    let mut b = bench(&bus, vec![s], None);
    let e = b.move_to(Target::Position("6D"), None).unwrap_err();
    assert!(
        e.ends_with(
            "jog it + (the clamp toward you), back to its clamp-away-from-you limit at +20°"
        ),
        "{e}"
    );
    assert!(writes(&bus).is_empty(), "a refusal sends nothing");
    // And that way it goes back.
    b.jog(TILT, 15.0).unwrap();
    let at = b.read(&[TILT], false).unwrap().servos[0].angle_deg;
    assert_eq!(at.map(f64::round), Some(20.0));
}

/// A `stand move` whose leg misses (Norm 200 on #3182) stops with both
/// servos' torque off, the one it never drove included: here the
/// rotation, left holding by another command, and already where the move
/// wants it (Vernon 307 on #3185). The refusal names the servo that
/// missed.
#[test]
fn a_move_whose_leg_misses_leaves_both_torques_off() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
    let mut other = Bus::new(bus.clone());
    other.set_torque(ROTATION, Torque::On).unwrap();
    bus.bus().set_short(TILT, 17);
    let mut b = bench(&bus, vec![stand()], None);
    let to = Target::Angles {
        tilt_deg: Some(90.0),
        rotation_deg: Some(0.0),
    };
    let e = b.move_to(to, None).unwrap_err();
    assert_eq!(
        e,
        "the stand's tilt servo stopped at +88.5°, short of +90°: something may be in its way. \
         The stand stopped with its torque off"
    );
    assert_eq!(
        bus.bus().position(ROTATION),
        Some(2048),
        "the rotation moved"
    );
    assert_eq!(bus.bus().torque_on(TILT), Some(false));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
}

/// `stand list`'s `told_apart` (#3220, Vernon 324 on #3227): a board
/// whose stand is kept by a port's name is in doubt, on Linux, while
/// another stand in the store is on a serial-less board; sure alone, and
/// sure when its own stands are kept under both its old and new keys.
#[test]
fn list_says_when_a_board_kept_by_port_name_is_in_doubt() {
    let board = ControllerInfo {
        port: "/dev/ttyUSB0".into(),
        key: ControllerKey::UsbPort("1-2".into()),
        product: None,
        usb_ids: Some((0x1a86, 0x55d3)),
    };
    let infos = [board.clone()];
    let store_of = |keys: &[ControllerKey]| {
        let mut store = StandStore::default();
        for k in keys {
            store.set(StandSettings::new(k.clone(), ROTATION, TILT));
        }
        store
    };
    let (old, other) = (
        ControllerKey::Port("/dev/ttyUSB0".into()),
        ControllerKey::Port("/dev/ttyUSB1".into()),
    );
    let linux = cfg!(target_os = "linux");
    let with_other = store_of(&[old.clone(), other.clone()]);
    assert_eq!(told_apart(&infos, &board, &with_other), !linux);
    assert!(told_apart(
        &infos,
        &board,
        &store_of(std::slice::from_ref(&old))
    ));
    let both_keys = store_of(&[old.clone(), board.key.clone()]);
    assert!(told_apart(&infos, &board, &both_keys));
    // Both keys beside another serial-less stand: the old one is in doubt,
    // so the board is, though its new key is sure (Vernon 324).
    let both_and_other = store_of(&[old, board.key.clone(), other]);
    assert_eq!(told_apart(&infos, &board, &both_and_other), !linux);
}

/// A read gives everything the servo reports of itself (#3342), in the
/// ST table's units: speed by the phase's unit, load and speed without
/// their direction bits, current at 6.5 mA a step without bit 15; and moves nothing.
#[test]
fn a_read_gives_every_value_the_servo_reports_in_its_units() {
    let bus = sim(&[(TILT, 2048), (ROTATION, count(30.0))]);
    {
        let mut sim = bus.bus();
        // The fine unit: one count a second a step.
        sim.set_phase(ROTATION, 0x0C);
        // Speed 410 counts/s the − way (bit 15), load 25.0 % the − way
        // (bit 10), 7.9 V, 41 °C, moving, 20 steps of current
        // with bit 15 set.
        sim.set_registers(
            ROTATION,
            register::PRESENT_SPEED,
            &(0x8000u16 | 410).to_le_bytes(),
        );
        sim.set_registers(
            ROTATION,
            register::PRESENT_LOAD,
            &(0x0400u16 | 250).to_le_bytes(),
        );
        // Its own protection: at 75 % for 1.5 s, down to 30 %.
        sim.set_registers(ROTATION, register::HOLDING_TORQUE, &[30, 150, 75]);
        // Protected from every other fault, not from an overload.
        sim.set_registers(TILT, register::UNLOAD_CONDITION, &[0x0F]);
        sim.set_registers(ROTATION, register::PRESENT_VOLTAGE, &[79, 41]);
        sim.set_registers(ROTATION, register::MOVING, &[1]);
        sim.set_registers(
            ROTATION,
            register::PRESENT_CURRENT,
            &0x8014u16.to_le_bytes(),
        );
    }
    let mut b = bench(&bus, vec![stand()], None);
    let r = b.read(&[ROTATION], false).unwrap();
    let s = &r.servos[0];
    assert!(
        (s.speed_deg_per_s - 410.0 * 360.0 / 4096.0).abs() < 1e-9,
        "{s:?}"
    );
    assert_eq!((s.load_pct, s.voltage_v, s.temperature_c), (25.0, 7.9, 41));
    assert_eq!((s.current_ma, s.moving), (130.0, true));
    assert_eq!(
        (s.firmware.as_str(), s.servo_version.as_str()),
        ("3.10", "9.3")
    );
    assert_eq!(
        (s.max_temperature_c, s.voltage_range_v, s.max_torque_pct),
        (70, [4.0, 8.0], 100.0)
    );
    assert_eq!(s.limits().as_deref(), Some("−150° to +150°"));
    let facts = s.facts();
    let names: Vec<&str> = facts.iter().map(|f| f.0).collect();
    assert_eq!(
        names,
        [
            "Bus ID",
            "Count",
            "Torque",
            "Faults",
            "Heaviest load",
            "Speed",
            "Load",
            "Voltage",
            "Temperature",
            "Current",
            "Moving",
            "Firmware",
            "Servo version",
            "Fault above",
            "Fault outside",
            "Torque limit",
            "Overload protection",
            "Then holds at"
        ]
    );
    let text = r.to_string();
    for want in [
        "speed 36.0°/s",
        "load 25.0%",
        "voltage 7.9 V",
        "temperature 41 °C",
        "current 130.0 mA",
        "moving yes",
        "firmware 3.10",
        "fault outside 4.0 to 8.0 V",
        "overload protection 75% for 1.5 s, then holds at 30%",
    ] {
        assert!(text.contains(want), "{want} in {text}");
    }
    let tilt = b.read(&[TILT], false).unwrap().to_string();
    assert!(
        tilt.contains("overload protection off, then holds at —"),
        "{tilt}"
    );
    assert!(writes(&bus).is_empty(), "reading moves nothing");
}

/// The Stand pane's Details (#3342): the stand's two servos read, and
/// Copy Details' text holds the software line, the read as the CLI prints
/// it and the stand's settings as kept; a pair the store keeps no stand
/// for says so. Both must answer.
#[test]
fn details_reads_the_stands_two_servos_and_its_settings() {
    let bus = sim(&[(TILT, 2048), (ROTATION, 2048), (7, 100)]);
    let mut b = bench(&bus, vec![stand()], None);
    let d = b.details([ROTATION, TILT]).unwrap();
    let ids: Vec<u8> = d.read().servos().iter().map(|s| s.bus_id).collect();
    assert_eq!(ids, vec![TILT, ROTATION], "only the stand's two");
    let text = d.text("Open Timegrapher 9.9.9");
    assert!(text.starts_with("Open Timegrapher 9.9.9\n"), "{text}");
    assert!(text.contains(&d.read().to_string()), "{text}");
    assert!(text.contains("Set Up settings:\n{"), "{text}");
    assert!(text.contains("\"limits_deg\""), "{text}");
    let none = b.details([TILT, 7]).unwrap().text("x");
    assert!(none.contains("Set Up settings: none kept"), "{none}");
    let e = b.details([TILT, 9]).unwrap_err();
    assert!(e.contains("no servo answers to bus ID 9"), "{e}");
    assert!(writes(&bus).is_empty(), "reading moves nothing");
}

/// An angle given whole turns away from one inside the limits is refused
/// as typed, never turned to that one (#3473), with nothing moved; the
/// limits themselves are reached.
#[test]
fn an_angle_whole_turns_outside_the_limits_is_refused_not_wrapped() {
    let at = |tilt_deg, rotation_deg| Target::Angles {
        tilt_deg,
        rotation_deg,
    };
    for (to, words) in [
        (at(Some(400.0), None), "400.0° is outside the tilt servo's"),
        (at(Some(355.0), None), "355.0° is outside the tilt servo's"),
        (
            at(Some(-360.0), None),
            "-360.0° is outside the tilt servo's",
        ),
        (
            at(None, Some(720.0)),
            "720.0° is outside the rotation servo's",
        ),
        (
            at(Some(30.0), Some(-270.0)),
            "-270.0° is outside the rotation servo's",
        ),
    ] {
        let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
        let mut b = bench(&bus, vec![stand()], None);
        let e = b.move_to(to, None).unwrap_err();
        assert!(e.contains(words), "{e}");
        assert!(writes(&bus).is_empty(), "{words}");
    }
    for deg in [-95.0, 95.0] {
        let bus = sim(&[(TILT, 2048), (ROTATION, 2048)]);
        let mut b = bench(&bus, vec![stand()], None);
        b.move_to(at(Some(deg), None), None).unwrap();
        assert_eq!(bus.bus().position(TILT), Some(count(deg)), "{deg}");
    }
}

/// Beside another USB device, the controller a stand is kept for is the one
/// meant (#4810), never where that is a guess: a stand on neither or on
/// both, or one kept by a port name the other board may have now.
#[test]
fn the_one_controller_with_a_stand_kept_is_told_from_the_rest() {
    let board = |port: &str, key: ControllerKey| ControllerInfo {
        port: port.into(),
        key,
        product: None,
        usb_ids: Some((0x1a86, 0x7523)),
    };
    let on = |keys: &[&ControllerKey]| {
        let mut store = StandStore::default();
        for k in keys {
            store.set(StandSettings::new((*k).clone(), ROTATION, TILT));
        }
        store
    };
    let (stand, sensor) = (
        ControllerKey::Serial("5A7B".into()),
        ControllerKey::UsbPort("1-9".into()),
    );
    let infos = [
        board("/dev/ttyUSB0", sensor.clone()),
        board("/dev/ttyACM0", stand.clone()),
    ];
    let port = |infos: &[ControllerInfo], store: &StandStore| {
        only_kept(infos, store).map(|i| i.port.clone())
    };
    assert_eq!(
        port(&infos, &on(&[&stand])).as_deref(),
        Some("/dev/ttyACM0")
    );
    assert_eq!(port(&infos, &on(&[])), None);
    assert_eq!(port(&infos, &on(&[&stand, &sensor])), None);
    // Kept, but not plugged in.
    assert_eq!(port(&infos[..1], &on(&[&stand])), None);
    // Kept before #3220 as ttyUSB0, which the sensor may have now: a
    // guess on Linux alone.
    let old = ControllerKey::Port("/dev/ttyUSB0".into());
    let both = [
        board("/dev/ttyUSB0", sensor),
        board("/dev/ttyUSB1", ControllerKey::UsbPort("1-2".into())),
    ];
    let want = (!cfg!(target_os = "linux")).then_some("/dev/ttyUSB0");
    assert_eq!(port(&both, &on(&[&old])).as_deref(), want);
}
