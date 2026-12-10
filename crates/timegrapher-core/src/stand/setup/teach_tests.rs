//! Set Up, variant B (S8): a stand built differently taught position by
//! position on a simulated controller. Positions keep their counts and
//! angles, past half a turn too; the limits hold every position taught;
//! teaching goes on where it stopped; Finish puts each seam in its gap.

use std::fs;

use super::*;
use crate::session::Position;
use crate::stand::controller::Controller;
use crate::stand::feetech::sim::{SimBus, SimServo};
use crate::stand::geometry::Direction;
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
    let d = std::env::temp_dir().join(format!("otg-teach-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d.join(store::STORE_FILE)
}

/// A Set Up of the stand on `bus`, keeping its settings in `store`.
fn set_up_over(bus: &SharedSim, store: &std::path::Path) -> SetUp {
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let bench = Bench::over(info, Controller::new(Box::new(bus.clone())), store);
    SetUp::on(bench, id(), store.to_path_buf())
}

/// A stand with its tilt servo (bus ID 1) at `counts[0]` and its rotation
/// servo (bus ID 2) at `counts[1]`, its roles kept and teaching started.
fn teaching(counts: [u16; 2], store: &std::path::Path) -> (SharedSim, SetUp) {
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, counts[0]),
        SimServo::new(HIGH, counts[1]),
    ]));
    let mut s = set_up_over(&bus, store);
    s.keep_roles(PROTOTYPE).unwrap();
    s.built_differently().unwrap();
    (bus, s)
}

fn kept(store: &std::path::Path) -> StandSettings {
    StandStore::load_from(store).unwrap().stands[0].clone()
}

/// Jog the servo playing `role` by `deg` in 15° steps.
fn jog_by(s: &mut SetUp, role: Role, deg: f64) {
    let steps = (deg / 15.0).abs().round() as usize;
    for _ in 0..steps {
        s.jog(role, 15.0_f64.copysign(deg)).unwrap();
    }
}

/// The angles each position was taught at, rotation then tilt.
fn rows(s: &SetUp) -> Vec<(Position, Option<[f64; 2]>)> {
    s.taught().iter().map(|r| (r.position, r.angles)).collect()
}

/// Within a degree: a 15° jog is 171 counts, a little over, so 18 of
/// them come to 270.5°.
fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1.0 && (a[1] - b[1]).abs() < 1.0
}

fn angles_of(s: &SetUp, p: Position) -> [f64; 2] {
    rows(s)
        .into_iter()
        .find(|(q, _)| *q == p)
        .and_then(|(_, a)| a)
        .unwrap_or_else(|| panic!("{} not taught", p.code()))
}

#[test]
fn each_position_keeps_both_servos_counts_and_angles() {
    let p = scratch("keeps");
    let (bus, mut s) = teaching([2048, 2048], &p);
    s.teach(Position::H12).unwrap();
    jog_by(&mut s, Role::Rotation, 90.0);
    s.teach(Position::H9).unwrap();
    jog_by(&mut s, Role::Tilt, 90.0);
    s.teach(Position::CH).unwrap();
    assert!(near(angles_of(&s, Position::H12), [0.0, 0.0]));
    assert!(near(angles_of(&s, Position::H9), [90.0, 0.0]));
    assert!(near(angles_of(&s, Position::CH), [90.0, 90.0]));
    let saved: Vec<Position> = (rows(&s).into_iter())
        .filter_map(|(q, a)| a.map(|_| q))
        .collect();
    assert_eq!(
        saved,
        vec![Position::CH, Position::H9, Position::H12],
        "the rows go in the order of Position::TEN, the rest not yet"
    );
    let k = kept(&p);
    let ch = k.taught(Position::CH).unwrap();
    let b = bus.bus();
    assert_eq!(
        (ch.tilt, ch.rotation),
        (b.position(LOW).unwrap(), b.position(HIGH).unwrap()),
        "the counts are where each servo stood"
    );
    assert_eq!(k.rotation.zero, Some(2048), "teaching started here");
    assert_eq!(k.rotation.direction, Some(Direction::Forward));
    let slack = crate::stand::geometry::EDGE_SLACK_DEG;
    let ch = angles_of(&s, Position::CH);
    assert_eq!(k.rotation.limits_deg, Some([-slack, ch[0] + slack]));
    assert_eq!(k.tilt.limits_deg, Some([-slack, ch[1] + slack]));
}

#[test]
fn teaching_one_position_again_keeps_the_last() {
    let p = scratch("again");
    let (_bus, mut s) = teaching([2048, 2048], &p);
    s.teach(Position::H3).unwrap();
    jog_by(&mut s, Role::Rotation, -45.0);
    s.teach(Position::H3).unwrap();
    assert_eq!(kept(&p).taught.len(), 1);
    let h3 = angles_of(&s, Position::H3);
    assert!(near(h3, [-45.0, 0.0]));
    let slack = crate::stand::geometry::EDGE_SLACK_DEG;
    assert_eq!(
        kept(&p).rotation.limits_deg,
        Some([h3[0] - slack, h3[0] + slack]),
        "the limits hold the positions taught, not one taught over"
    );
}

#[test]
fn a_position_past_half_a_turn_keeps_its_angle_across_the_seam() {
    let p = scratch("seam");
    // The rotation starts near the seam, so the jog passes it.
    let (bus, mut s) = teaching([2048, 4000], &p);
    s.teach(Position::H12).unwrap();
    jog_by(&mut s, Role::Rotation, 270.0);
    s.teach(Position::H3).unwrap();
    assert_ne!(bus.bus().offset(HIGH), Some(0), "the servo was recentred");
    assert!(near(angles_of(&s, Position::H12), [0.0, 0.0]));
    assert!(near(angles_of(&s, Position::H3), [270.0, 0.0]));
    let k = kept(&p);
    let [low, high] = k.rotation.limits_deg.unwrap();
    assert!(low < 0.0 && high > 270.0, "{low} {high}");
}

#[test]
fn teaching_goes_on_where_it_stopped() {
    let p = scratch("resume");
    let (bus, mut s) = teaching([2048, 2048], &p);
    s.teach(Position::H12).unwrap();
    jog_by(&mut s, Role::Rotation, 90.0);
    jog_by(&mut s, Role::Tilt, 90.0);
    s.teach(Position::CH).unwrap();
    drop(s);
    // Set Up again: Motors keeps the same roles, and teaching goes on
    // from where the stand stands.
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.built_differently().unwrap();
    assert!(near(angles_of(&s, Position::CH), [90.0, 90.0]));
    jog_by(&mut s, Role::Rotation, -180.0);
    s.teach(Position::CB).unwrap();
    assert!(near(angles_of(&s, Position::CB), [-90.0, 90.0]));
    assert!(near(angles_of(&s, Position::H12), [0.0, 0.0]));
    assert_eq!(kept(&p).taught.len(), 3);
}

#[test]
fn another_stand_starts_afresh_where_it_stands() {
    let p = scratch("afresh");
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, 1000),
        SimServo::new(HIGH, 3000),
    ]));
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    // Matched as the reference design first, then built differently.
    s.matched().unwrap();
    jog_by(&mut s, Role::Rotation, 30.0);
    s.built_differently().unwrap();
    let k = kept(&p);
    assert_eq!(k.rotation.zero, bus.bus().position(HIGH), "zero is here");
    assert_eq!(k.rotation.limits_deg, None);
    assert!(rows(&s).iter().all(|(_, a)| a.is_none()));
}

#[test]
fn limits_that_leave_too_little_of_a_turn_are_refused_and_nothing_kept() {
    let p = scratch("wide");
    let (_bus, mut s) = teaching([2048, 2048], &p);
    s.teach(Position::H12).unwrap();
    let before = kept(&p);
    // A free jog goes at most 350° from where teaching started.
    jog_by(&mut s, Role::Rotation, 360.0);
    let e = s.teach(Position::H3).unwrap_err();
    assert!(e.contains("must leave at least 10°"), "{e}");
    // The jog recentred the servo, so counts moved; the angles didn't.
    let after = kept(&p);
    assert!(after.taught(Position::H3).is_none());
    assert_eq!(after.rotation.limits_deg, before.rotation.limits_deg);
    assert!(near(angles_of(&s, Position::H12), [0.0, 0.0]));
}

#[test]
fn nothing_is_taught_before_my_stand_is_built_differently() {
    let p = scratch("first");
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, 2048),
        SimServo::new(HIGH, 2048),
    ]));
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    assert!(s.teach(Position::H12).is_err());
    s.matched().unwrap();
    assert!(s.teach(Position::H12).is_err(), "Match isn't teaching");
    assert!(kept(&p).taught.is_empty());
}

#[test]
fn match_forgets_positions_taught() {
    let p = scratch("match");
    let (_bus, mut s) = teaching([2048, 2048], &p);
    s.teach(Position::H12).unwrap();
    s.keep_roles(PROTOTYPE).unwrap();
    assert_eq!(kept(&p).taught.len(), 1, "Motors keeps them");
    s.matched().unwrap();
    assert!(kept(&p).taught.is_empty());
}

#[test]
fn finish_puts_each_seam_in_its_gap_and_names_what_isnt_taught() {
    let p = scratch("finish");
    let (bus, mut s) = teaching([2048, 4000], &p);
    s.teach(Position::H12).unwrap();
    jog_by(&mut s, Role::Rotation, 270.0);
    s.teach(Position::H3).unwrap();
    jog_by(&mut s, Role::Rotation, -90.0);
    let words = s.finish_taught(PositionNames::HourUp).unwrap();
    assert_eq!(words.len(), 8);
    assert_eq!(
        words[0],
        "CH isn't taught, so the stand can't turn the watch to it."
    );
    let k = kept(&p);
    assert!(k.set_up(), "set up");
    assert!(k.stand().is_none(), "not the reference design");
    for (servo, role) in [(&k.rotation, Role::Rotation), (&k.tilt, Role::Tilt)] {
        assert!(servo.axis(role).unwrap().seam_in_gap(), "{role:?}");
    }
    assert!(near(angles_of(&s, Position::H3), [270.0, 0.0]));
    assert!(near(angles_of(&s, Position::H12), [0.0, 0.0]));
    let b = bus.bus();
    assert!([LOW, HIGH].iter().all(|&i| b.torque_on(i) == Some(false)));
    assert!(s.teach(Position::H9).is_err(), "teaching ended");
}

#[test]
fn finish_waits_for_a_position() {
    let p = scratch("finish-none");
    let (_bus, mut s) = teaching([2048, 2048], &p);
    assert!(s.finish_taught(PositionNames::HourUp).is_err());
    assert_eq!(kept(&p).rotation.limits_deg, None);
}

#[test]
fn a_taught_stand_is_set_up_once_its_seams_sit_in_its_gaps() {
    let mut s = StandSettings::new(key(), HIGH, LOW);
    for servo in [&mut s.rotation, &mut s.tilt] {
        servo.zero = Some(2048);
        servo.direction = Some(Direction::Forward);
        servo.limits_deg = Some([-1.0, 91.0]);
    }
    assert!(s.stand().is_some(), "untaught: the reference design");
    s.teach(Position::H12, 2048, 2048);
    assert!(s.stand().is_none());
    assert!(s.set_up());
    // Zero near the seam: the limits hold count 0.
    s.rotation.zero = Some(100);
    s.rotation.limits_deg = Some([-20.0, 91.0]);
    assert!(!s.set_up(), "a seam inside the limits: Finish not done");
    s.taught.clear();
    assert!(s.set_up(), "the reference design, matched and limited");
}
