//! Pairing a stand with a station: the stands found on each controller,
//! their names, the controller a pairing finds after a replug, and the
//! servo a wiggle turns.

use super::*;
use crate::stand::geometry::Direction;
use crate::stand::store::ServoSettings;

fn info(port: &str, key: ControllerKey) -> ControllerInfo {
    ControllerInfo {
        port: port.into(),
        key,
        product: None,
        usb_ids: None,
    }
}

fn serial(s: &str) -> ControllerKey {
    ControllerKey::Serial(s.into())
}

/// A stand kept on `key` with rotation on `rotation` and tilt on `tilt`,
/// set up where `set_up`.
fn kept_on(key: ControllerKey, rotation: u8, tilt: u8, set_up: bool) -> StandSettings {
    let mut s = StandSettings::new(key, rotation, tilt);
    if set_up {
        for (servo, z) in [(&mut s.rotation, 2048), (&mut s.tilt, 2048)] {
            *servo = ServoSettings {
                direction: Some(Direction::Forward),
                zero: Some(z),
                limits_deg: Some([-150.0, 150.0]),
                ..ServoSettings::new(servo.bus_id)
            };
        }
    }
    s
}

#[test]
fn two_servos_answering_are_one_stand_and_others_say_why_not() {
    let infos = [
        info("/dev/ttyACM0", serial("B")),
        info("/dev/ttyACM1", serial("A")),
        info("/dev/ttyACM2", serial("C")),
        info("/dev/ttyACM3", serial("D")),
    ];
    let found = stands_on(&infos, &[], |i| match i.port.as_str() {
        "/dev/ttyACM0" => Ok(vec![1, 2]),
        "/dev/ttyACM1" => Ok(vec![3, 4]),
        "/dev/ttyACM2" => Ok(vec![1]),
        _ => Err("busy".into()),
    });
    let ids: Vec<_> = found.stands.iter().map(|s| s.id.clone()).collect();
    // Named in the order of their identities, not of the ports.
    assert_eq!(
        ids,
        [
            StandId::new(serial("A"), 3, 4),
            StandId::new(serial("B"), 1, 2)
        ]
    );
    let names: Vec<_> = found.stands.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Stand A", "Stand B"]);
    assert!(found.stands.iter().all(|s| !s.set_up));
    assert_eq!(
        found.stands[1].detail,
        "Controller with USB serial number B, servos on bus IDs 1 and 2"
    );
    assert_eq!(
        found.notes,
        [
            "Only one servo answers on /dev/ttyACM2 (bus ID 1); a stand has two.",
            "Couldn't look on /dev/ttyACM3: busy"
        ]
    );
}

/// A controller with stands kept for it gives those, and isn't asked who
/// answers: it may carry two stands, or a servo given another ID.
#[test]
fn stands_kept_for_a_controller_are_its_stands_without_a_scan() {
    let infos = [info("sim:1", ControllerKey::Sim(1))];
    let kept = [
        kept_on(ControllerKey::Sim(1), 2, 1, true),
        kept_on(ControllerKey::Sim(1), 4, 3, false),
        kept_on(ControllerKey::Sim(2), 2, 1, true),
    ];
    let found = stands_on(&infos, &kept, |_| {
        panic!("scanned a controller with stands kept")
    });
    let got: Vec<_> = found
        .stands
        .iter()
        .map(|s| (s.id.bus_ids, s.set_up))
        .collect();
    assert_eq!(got, [([1, 2], true), ([3, 4], false)]);
    assert!(found.notes.is_empty());
}

/// A stand taught position by position and finished is listed as set up,
/// though it has no reference geometry (Vernon 253).
#[test]
fn a_finished_taught_stand_is_listed_as_set_up() {
    let infos = [info("sim:1", ControllerKey::Sim(1))];
    let mut taught = kept_on(ControllerKey::Sim(1), 2, 1, true);
    taught.teach(crate::session::Position::H12, [0, 0]);
    assert!(taught.stand().is_none(), "no reference geometry");
    let found = stands_on(&infos, &[taught], |_| panic!("scanned"));
    let got: Vec<_> = found.stands.iter().map(|s| s.set_up).collect();
    assert_eq!(got, [true]);
}

#[test]
fn no_servo_and_too_many_servos_say_so() {
    let infos = [info("a", serial("A")), info("b", serial("B"))];
    let found = stands_on(&infos, &[], |i| match i.port.as_str() {
        "a" => Ok(vec![]),
        _ => Ok(vec![1, 2, 3]),
    });
    assert!(found.stands.is_empty());
    assert_eq!(
        found.notes,
        [
            "No servo answers on a.",
            "3 servos answer on b; a stand has two."
        ]
    );
}

#[test]
fn stands_past_z_are_named_by_number() {
    assert_eq!(name(0), "Stand A");
    assert_eq!(name(25), "Stand Z");
    assert_eq!(name(26), "Stand 27");
}

/// #3030, Identity: a board with a USB serial number keeps its pairing
/// when plugged into another port; one known by its port does not.
#[test]
fn a_pairing_finds_its_controller_in_another_port() {
    let paired = StandId::new(serial("5A7C"), 1, 2);
    let now = [
        info("/dev/ttyACM0", serial("OTHER")),
        info("/dev/ttyACM1", serial("5A7C")),
    ];
    assert_eq!(
        controller_of(&now, &paired).map(|i| i.port.as_str()),
        Some("/dev/ttyACM1")
    );
    let by_port = StandId::new(ControllerKey::Port("/dev/ttyUSB0".into()), 1, 2);
    let moved = [info(
        "/dev/ttyUSB1",
        ControllerKey::Port("/dev/ttyUSB1".into()),
    )];
    assert_eq!(controller_of(&moved, &by_port), None);
}

#[test]
fn a_stand_kept_through_settings_comes_back_the_same() {
    for id in [
        StandId::new(serial("5A7C"), 2, 1),
        StandId::new(ControllerKey::Port("COM3".into()), 1, 2),
        StandId::new(ControllerKey::Sim(2), 1, 2),
    ] {
        let text = serde_json::to_string(&id).unwrap();
        assert_eq!(
            serde_json::from_str::<StandId>(&text).unwrap(),
            id,
            "{text}"
        );
    }
}

/// Wiggle turns the rotation servo, as Find will; before Set Up says
/// which that is, the higher bus ID, the reference stand's rotation.
#[test]
fn a_wiggle_turns_the_rotation_servo_or_the_higher_bus_id() {
    let id = StandId::new(serial("A"), 1, 2);
    assert_eq!(wiggle_servo(&id, &[]), 2);
    // Set Up found the rotation servo on bus ID 1.
    let kept = [kept_on(serial("A"), 1, 2, false)];
    assert_eq!(wiggle_servo(&id, &kept), 1);
    // A stand with the same IDs on another controller isn't this one.
    let elsewhere = [kept_on(serial("B"), 1, 2, false)];
    assert_eq!(wiggle_servo(&id, &elsewhere), 2);
}

/// A kept stand this build can't read is none, not an error, and one
/// with its bus IDs the other way round reads as the stand it is.
#[test]
fn a_kept_stand_reads_leniently() {
    let read = |text: &str| StandId::from_kept(serde_json::from_str(text).unwrap());
    assert_eq!(read(r#"{"controller":{"usb":"X"},"bus_ids":[1,2]}"#), None);
    assert_eq!(read(r#"{"controller":{"sim":1},"bus_ids":[1,2,3]}"#), None);
    assert_eq!(read(r#""stand""#), None);
    assert_eq!(
        read(r#"{"controller":{"serial":"5A7C"},"bus_ids":[2,1]}"#),
        Some(StandId::new(serial("5A7C"), 1, 2))
    );
}

/// Before any look, the stands the stations keep are found by listing the
/// ports alone: those whose controller is plugged in, wherever, as kept
/// stands, set up as the stands' settings say.
#[test]
fn kept_stands_are_connected_by_their_controller_alone() {
    let infos = [info("/dev/ttyACM4", serial("A"))];
    let a = StandId::new(serial("A"), 1, 2);
    let b = StandId::new(serial("B"), 1, 2);
    let kept = [kept_on(serial("A"), 2, 1, true)];
    let got = kept_connected(&infos, &[a.clone(), b], &kept);
    assert_eq!(
        got,
        [FoundStand {
            id: a.clone(),
            name: "Kept Stand".into(),
            detail: "Controller with USB serial number A, servos on bus IDs 1 and 2".into(),
            set_up: true,
        }]
    );
    assert!(!kept_connected(&infos, &[a], &[])[0].set_up);
}

/// A board kept by its port is sure alone and unsure beside another board
/// with no serial number, which may have its port name now (#3220); beside
/// a board with a serial number, or a simulated one, it is sure, and so is
/// a board kept by its serial number, or a simulated one, beside any.
#[test]
fn a_board_kept_by_port_is_unsure_beside_another() {
    let usb = |port: &str, key: ControllerKey| ControllerInfo {
        usb_ids: Some((0x1a86, 0x55d3)),
        ..info(port, key)
    };
    let by_port = ControllerKey::Port("/dev/ttyUSB0".into());
    let alone = [usb("/dev/ttyUSB0", by_port.clone())];
    assert!(told_apart(&alone, &by_port));
    let with_sim = [alone[0].clone(), info("sim:1", ControllerKey::Sim(1))];
    assert!(told_apart(&with_sim, &by_port));
    let pair = [
        alone[0].clone(),
        usb("/dev/ttyUSB1", ControllerKey::Port("/dev/ttyUSB1".into())),
    ];
    assert!(!told_apart(&pair, &by_port));
    let beside_serial = [alone[0].clone(), usb("/dev/ttyUSB1", serial("5A7B"))];
    assert!(told_apart(&beside_serial, &by_port));
    assert!(told_apart(&beside_serial, &serial("5A7B")));
    assert!(told_apart(&pair, &ControllerKey::Sim(1)));
}
