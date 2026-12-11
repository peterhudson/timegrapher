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

const HOUR_UP: PositionNames = PositionNames::HourUp;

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

/// A stand with its tilt servo (bus ID 1) at `counts[0]` and its rotation
/// servo (bus ID 2) at `counts[1]`, its roles kept and teaching started.
fn teaching(counts: [u16; 2], store: &std::path::Path) -> (SharedSim, SetUp) {
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, counts[0]),
        SimServo::new(HIGH, counts[1]),
    ]));
    let mut s = set_up_over(&bus, store);
    s.keep_roles(PROTOTYPE).unwrap();
    reach_kept(store);
    s.built_differently().unwrap();
    (bus, s)
}

fn position(bus: &SharedSim, id: u8) -> u16 {
    bus.bus().position(id).expect("servo on the bus")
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
    let from_zero = |id: u8| i32::from(b.position(id).unwrap()) - 2048;
    assert_eq!(
        ch.at(),
        [from_zero(HIGH), from_zero(LOW)],
        "the counts are where each servo stood, from its zero"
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
        Some([h3[0] - slack, slack]),
        "while teaching, the limits hold every pose since it started"
    );
    s.finish_taught(HOUR_UP).unwrap();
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
    // Opened again: the cable winds kept agree, and the person confirms
    // what they see (Norm 192 on #3099, section 3).
    s.confirm_wind().unwrap();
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
    let slack = crate::stand::geometry::EDGE_SLACK_DEG;
    assert_eq!(k.rotation.limits_deg, Some([-slack, slack]), "around here");
    assert!(rows(&s).iter().all(|(_, a)| a.is_none()));
}

/// Where the stand stands now, rotation then tilt, from where teaching
/// started.
fn angles_of_now(s: &SetUp) -> [f64; 2] {
    s.angles().expect("teaching")
}

#[test]
fn plus_makes_the_angle_the_rows_show_go_up() {
    // Teach's + buttons jog +1° (the sheet's step 1°): the row's angle
    // goes up by 1° whichever way the servo turns as its count rises.
    for direction in [Direction::Forward, Direction::Reversed] {
        let p = scratch("plus");
        let bus = SharedSim::new(SimBus::new(vec![
            SimServo::new(LOW, 2048),
            SimServo::new(HIGH, 2048),
        ]));
        let mut s = set_up_over(&bus, &p);
        s.keep_roles(PROTOTYPE).unwrap();
        s.keep(|k| {
            k.rotation.direction = Some(direction);
            k.tilt.direction = Some(direction);
        })
        .unwrap();
        s.built_differently().unwrap();
        s.jog(Role::Rotation, 1.0).unwrap();
        s.teach(Position::H12).unwrap();
        let a = angles_of(&s, Position::H12);
        assert!(
            (a[0] - 1.0).abs() < 0.1 && a[1] == 0.0,
            "{direction:?} {a:?}"
        );
        s.jog(Role::Tilt, 1.0).unwrap();
        s.teach(Position::H12).unwrap();
        let a = angles_of(&s, Position::H12);
        assert!((a[1] - 1.0).abs() < 0.1, "{direction:?} {a:?}");
    }
}

#[test]
fn a_reversed_servo_goes_on_at_the_angle_it_was_left_at() {
    // Vernon 253: a rotation kept Reversed (It Went the Other Way on
    // Check) reads its angle the same way after the sheet is opened again.
    let p = scratch("reversed");
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, 2048),
        SimServo::new(HIGH, 2048),
    ]));
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.keep(|k| k.rotation.direction = Some(Direction::Reversed))
        .unwrap();
    reach_kept(&p);
    s.built_differently().unwrap();
    jog_by(&mut s, Role::Rotation, 90.0);
    s.teach(Position::H9).unwrap();
    let before = s.angles().unwrap();
    assert!(near(before, [90.0, 0.0]), "{before:?}");
    drop(s);
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    // Opened again: the cable winds kept agree, and the person confirms
    // what they see (Norm 192 on #3099, section 3).
    s.confirm_wind().unwrap();
    s.built_differently().unwrap();
    let after = s.angles().unwrap();
    assert!(near(after, before), "{before:?} then {after:?}");
    s.jog(Role::Rotation, 1.0).unwrap();
    let up = s.angles().unwrap();
    assert!(
        (up[0] - before[0] - 1.0).abs() < 0.1,
        "{before:?} {after:?} {up:?}"
    );
}

#[test]
fn a_jog_that_would_leave_too_little_of_a_turn_is_refused_and_moves_nothing() {
    let p = scratch("wide");
    let (bus, mut s) = teaching([2048, 2048], &p);
    s.teach(Position::H12).unwrap();
    // The tilt: the rotation's free jog now stops inside its reach (Norm
    // 192 on #3099), short of this. 23 steps of 15°: the limits then span
    // 345.7° and the slack.
    jog_by(&mut s, Role::Tilt, 345.0);
    let before = kept(&p).tilt.limits_deg.unwrap();
    let at = position(&bus, LOW);
    let e = s.jog(Role::Tilt, 15.0).unwrap_err();
    let turned = angles_of_now(&s)[1];
    assert_eq!(
        e,
        format!(
            "the tilt can't turn further this way: it has turned through {turned:.0}° since \
             teaching started, and it can turn through at most 348°. Take a smaller step, or \
             reach the position the other way round"
        )
    );
    assert_eq!(MOST_TURN_DEG, 348.0);
    assert_eq!(position(&bus, LOW), at, "nothing moved");
    assert_eq!(kept(&p).tilt.limits_deg, Some(before), "nothing kept");
    // The other way still goes, and CB saves where it is.
    s.jog(Role::Tilt, -15.0).unwrap();
    s.teach(Position::CB).unwrap();
}

/// Norm 183 on #3073: a sheet closed with the servo jogged far from what
/// was saved comes back to the angle it is truly at, not one a turn off.
#[test]
fn a_sheet_closed_far_from_what_was_saved_goes_on_at_the_true_angle() {
    for (start, away) in [(0, 195.0), (512, -240.0), (1536, 240.0)] {
        let p = scratch("closed-far");
        let (bus, mut s) = teaching([start, 2048], &p);
        s.teach(Position::CH).unwrap();
        jog_by(&mut s, Role::Tilt, away);
        let wound = angles_of_now(&s)[1];
        assert!((wound - away).abs() < 1.0, "{start}: {wound}");
        drop(s);
        let mut s = set_up_over(&bus, &p);
        assert_eq!(s.outside("Stand B").unwrap(), None, "{start}: inside");
        s.keep_roles(PROTOTYPE).unwrap();
        s.confirm_wind().unwrap();
        s.built_differently().unwrap();
        let back = angles_of_now(&s)[1];
        assert!((back - wound).abs() < 1.0, "{start}: {back} for {wound}");
    }
}

/// Felix 43 on #3073: a taught stand turned by hand opens on the outside
/// prompt, which names Teach's buttons, never the reference design's.
#[test]
fn a_taught_stand_turned_by_hand_names_teachs_buttons_to_bring_it_back() {
    let p = scratch("by-hand");
    let (bus, mut s) = teaching([2048, 2048], &p);
    s.teach(Position::H12).unwrap();
    drop(s);
    // The tilt sags 30° up, past its high limit, with the torque off.
    assert!(bus.bus().turn_by_hand(LOW, 2048 + 341));
    let mut s = set_up_over(&bus, &p);
    assert_eq!(
        s.outside("Stand B").unwrap().as_deref(),
        Some(
            "Stand B is outside its limits, probably turned by hand while off. Press − to bring \
             the tilt back between them."
        )
    );
    s.keep_roles(PROTOTYPE).unwrap();
    let e = s.jog(Role::Tilt, 1.0).unwrap_err();
    assert_eq!(
        e,
        "that way takes the tilt further from its limits: press − to bring it back between them"
    );
    s.jog(Role::Tilt, -15.0).unwrap();
}

#[test]
fn a_stand_left_before_any_save_is_still_being_taught() {
    let p = scratch("left");
    let (bus, s) = teaching([2048, 2048], &p);
    drop(s);
    let kept_now = kept(&p);
    assert!(kept_now.stand().is_none(), "not the reference design");
    assert!(!kept_now.set_up(), "not set up yet");
    // The tilt sags 30° up, past its limits, with the torque off.
    assert!(bus.bus().turn_by_hand(LOW, 2048 + 341));
    let mut s = set_up_over(&bus, &p);
    assert!(s.is_taught(), "Set Up opens on Teach");
    assert_eq!(
        s.outside("Stand B").unwrap().as_deref(),
        Some(
            "Stand B is outside its limits, probably turned by hand while off. Press − to bring \
             the tilt back between them."
        )
    );
    s.keep_roles(PROTOTYPE).unwrap();
    assert!(kept(&p).taught_way(), "Motors keeps the teaching mark");
    assert!(!kept(&p).set_up());
    s.matched().unwrap();
    assert!(!s.is_taught(), "Match makes it the reference design");
    assert!(!kept(&p).teaching);
}

#[test]
fn a_stand_left_half_taught_is_not_set_up_until_finish() {
    let p = scratch("half");
    let (bus, mut s) = teaching([2048, 2048], &p);
    s.teach(Position::H12).unwrap();
    drop(s);
    assert!(kept(&p).teaching);
    assert!(kept(&p).stand().is_none());
    assert!(!kept(&p).set_up(), "Finish wasn't pressed");
    let mut s = set_up_over(&bus, &p);
    assert!(s.is_taught(), "Set Up opens on Teach");
    s.keep_roles(PROTOTYPE).unwrap();
    s.confirm_wind().unwrap();
    s.built_differently().unwrap();
    assert!(near(angles_of(&s, Position::H12), [0.0, 0.0]), "it goes on");
    s.finish_taught(HOUR_UP).unwrap();
    assert!(!kept(&p).teaching);
    assert!(kept(&p).set_up());
    assert!(kept(&p).stand().is_none(), "still not the reference design");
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
    assert!(
        !kept(&p).taught_way(),
        "the reference design again (Vernon 253)"
    );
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
    assert!(kept(&p).taught.is_empty());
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
    s.teach(Position::H12, [0, 0]);
    assert!(s.stand().is_none());
    assert!(s.set_up());
    // Zero near the seam: the limits hold count 0.
    s.rotation.zero = Some(100);
    s.rotation.limits_deg = Some([-20.0, 91.0]);
    assert!(!s.set_up(), "a seam inside the limits: Finish not done");
    s.taught.clear();
    assert!(s.set_up(), "the reference design, matched and limited");
}
