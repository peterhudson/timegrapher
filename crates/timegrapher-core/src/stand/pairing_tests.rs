//! Pairing a stand with a station: the stands found on each controller,
//! their names, the controller a pairing finds after a replug, and the
//! servo a wiggle turns.

use super::*;
use crate::stand::geometry::Direction;
use crate::stand::store::{ServoSettings, StandStore};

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

/// [`super::told_apart`] as on Linux, where a port's name follows the
/// order boards are found, whatever system runs the tests.
fn told_apart(infos: &[ControllerInfo], key: &ControllerKey, others: &[ControllerKey]) -> bool {
    told_apart_on(infos, key, others, true)
}

/// On macOS and Windows a port's name is given by USB port, so two
/// serial-less boards kept by port name are sure, beside each other and
/// beside another station's (Max 153 on #3227).
#[test]
fn a_port_name_is_sure_off_linux() {
    let a = ControllerKey::Port("/dev/cu.usbserial-1420".into());
    let b = ControllerKey::Port("/dev/cu.usbserial-1430".into());
    let both = [
        info("/dev/cu.usbserial-1420", a.clone()),
        info("/dev/cu.usbserial-1430", b.clone()),
    ];
    assert!(told_apart_on(&both, &a, std::slice::from_ref(&b), false));
    assert!(!told_apart_on(&both, &a, std::slice::from_ref(&b), true));
}

/// A serial-less board as Linux lists it since #3220: by its USB port path.
fn usb_board(tty: &str, path: &str) -> ControllerInfo {
    ControllerInfo {
        usb_ids: Some((0x1a86, 0x55d3)),
        ..info(tty, ControllerKey::UsbPort(path.into()))
    }
}

fn tty(p: &str) -> ControllerKey {
    ControllerKey::Port(p.into())
}

/// A stand kept by a board's port name before #3220 is still found on the
/// board that has that name now, known by its USB port path; a board
/// kept by a serial number or path is found only by it.
#[test]
fn an_old_port_key_still_finds_its_board() {
    let board = usb_board("/dev/ttyUSB0", "1-2");
    assert!(board.has(&tty("/dev/ttyUSB0")));
    assert!(board.has(&ControllerKey::UsbPort("1-2".into())));
    assert!(!board.has(&tty("/dev/ttyUSB1")));
    assert!(!board.has(&ControllerKey::UsbPort("1-3".into())));
    let serial_board = info("/dev/ttyUSB0", serial("5A7B"));
    assert!(!serial_board.has(&tty("/dev/ttyUSB0")));
}

/// Only an old port-name key can be in doubt (#3220; Norm 224 and Hugh 189
/// on #3227): unsure while another station keeps a board with no serial
/// number, by port name or USB port path, plugged in or not, or another
/// such board is plugged in; sure
/// alone, and beside boards with a serial number or simulated ones. A key
/// by serial number, USB port path or simulation is always sure.
#[test]
fn an_old_port_key_is_unsure_beside_another() {
    let (a, b) = (tty("/dev/ttyUSB0"), tty("/dev/ttyUSB1"));
    // Only B's board plugged in, named ttyUSB0 now; B's stand is kept as
    // ttyUSB1 by the other station.
    let only_b = [usb_board("/dev/ttyUSB0", "1-3")];
    assert!(!told_apart(&only_b, &a, std::slice::from_ref(&b)));
    // A alone, kept by no other station: sure.
    assert!(told_apart(&only_b, &a, &[]));
    assert!(told_apart(
        &only_b,
        &a,
        &[serial("5A7B"), ControllerKey::Sim(1)]
    ));
    // B has been kept again by its port path: still unsure (Norm 224 at
    // 3d54c81).
    assert!(!told_apart(
        &only_b,
        &a,
        &[ControllerKey::UsbPort("1-3".into())]
    ));
    // Another serial-less board plugged in.
    let both = [
        usb_board("/dev/ttyUSB0", "1-2"),
        usb_board("/dev/ttyUSB1", "1-3"),
    ];
    assert!(!told_apart(&both, &a, &[]));
    let beside_serial = [
        usb_board("/dev/ttyUSB0", "1-2"),
        info("/dev/ttyUSB1", serial("5A7B")),
        info("sim:1", ControllerKey::Sim(1)),
    ];
    assert!(told_apart(&beside_serial, &a, &[serial("5A7B")]));
    for sure in [
        serial("5A7B"),
        ControllerKey::UsbPort("1-2".into()),
        ControllerKey::Sim(1),
    ] {
        assert!(told_apart(&both, &sure, std::slice::from_ref(&b)));
    }
}

/// Once sure, a stand kept by an old port name is kept by its board's USB
/// port path, in the store too, and the next launch is sure with the
/// other station's old key still kept (#3220). A key that is already the
/// board's own, or a board not plugged in, gives none.
#[test]
fn a_sure_old_key_is_kept_again_by_port_path() {
    let only_a = [usb_board("/dev/ttyUSB0", "1-2")];
    let old = StandId::new(tty("/dev/ttyUSB0"), 1, 2);
    assert!(told_apart(&only_a, &old.controller, &[]));
    let key = key_again(&only_a, &old).unwrap();
    assert_eq!(key, ControllerKey::UsbPort("1-2".into()));
    let mut store = StandStore::default();
    store.set(StandSettings::new(old.controller.clone(), 2, 1));
    store.set(StandSettings::new(tty("/dev/ttyUSB1"), 2, 1));
    store.rekey(&old.controller, &key);
    let kept: Vec<&ControllerKey> = store.stands.iter().map(|s| &s.controller).collect();
    assert_eq!(kept, [&key, &tty("/dev/ttyUSB1")]);
    let new = StandId::new(key.clone(), 1, 2);
    assert!(told_apart(&only_a, &new.controller, &[tty("/dev/ttyUSB1")]));
    assert_eq!(key_again(&only_a, &new), None);
    assert_eq!(key_again(&[], &old), None);
}

/// Listing the ports (#3220): each kept stand missing, sure or unsure, and
/// whether a controller no station keeps is plugged in. Two boards with
/// no serial number kept by their old port names are both unsure; one
/// kept by its USB port path beside them is sure; a controller a station
/// keeps by its old port name is kept, not unkept.
#[test]
fn listing_says_which_kept_stands_are_sure_and_whether_one_is_unkept() {
    let both = [
        usb_board("/dev/ttyUSB0", "1-2"),
        usb_board("/dev/ttyUSB1", "1-3"),
    ];
    let a = StandId::new(tty("/dev/ttyUSB0"), 1, 2);
    let b = StandId::new(tty("/dev/ttyUSB1"), 1, 2);
    let gone = StandId::new(serial("5A7B"), 1, 2);
    let listed = listed_in(&both, &[a.clone(), b.clone(), gone.clone()], true);
    assert_eq!(listed.ports, ["/dev/ttyUSB0", "/dev/ttyUSB1"]);
    assert_eq!(listed.kept, [Kept::Unsure, Kept::Unsure, Kept::Missing]);
    assert!(!listed.unkept);
    // Off Linux a port's name is given by USB port: sure.
    let off = listed_in(&both, &[a.clone(), b.clone()], false);
    assert_eq!(off.kept, [Kept::Sure, Kept::Sure]);
    // One kept by its path: sure; the other board kept by no station.
    let by_path = StandId::new(ControllerKey::UsbPort("1-2".into()), 1, 2);
    let listed = listed_in(&both, std::slice::from_ref(&by_path), true);
    assert_eq!(listed.kept, [Kept::Sure]);
    assert!(listed.unkept);
    // Nothing kept, nothing plugged in.
    assert_eq!(listed_in(&[], &[], true), Listed::default());
    assert!(listed_in(&both, &[], true).unkept);
}

/// A stand moves to its board's new key with the stand kept again, keeping
/// its own bus IDs; a stand on another board doesn't (Felix 67 on #3235).
#[test]
fn every_stand_on_a_board_kept_again_moves_with_it() {
    let id = |n: usize, a: u8, b: u8| StandId::new(ControllerKey::Sim(n), a, b);
    let (from, to) = (id(1, 1, 2), id(7, 1, 2));
    assert_eq!(id(1, 3, 4).kept_again(&from, &to), Some(id(7, 3, 4)));
    assert_eq!(from.kept_again(&from, &to), Some(to.clone()));
    assert_eq!(id(2, 3, 4).kept_again(&from, &to), None);
}

/// Kept again, a stand's board is re-keyed in the stands' settings file
/// too, every stand on it, the others left as they are; a store with no
/// stand on that board isn't written (Vernon 330 on #3235).
#[test]
fn keeping_a_stand_again_rekeys_the_stands_file() {
    let dir = std::env::temp_dir().join(format!("otg-keep-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("stands.json");
    let only_a = [usb_board("/dev/ttyUSB0", "1-2")];
    let old = StandId::new(tty("/dev/ttyUSB0"), 1, 2);
    let new_key = ControllerKey::UsbPort("1-2".into());
    // No file: nothing written, the new id given.
    let kept = keep_again_at(&only_a, &old, Some(&p)).unwrap();
    assert_eq!(kept, Some(StandId::new(new_key.clone(), 1, 2)));
    assert!(!p.exists());
    StandStore::update_at(&p, |s| {
        s.set(StandSettings::new(old.controller.clone(), 2, 1));
        s.set(StandSettings::new(old.controller.clone(), 4, 3));
        s.set(StandSettings::new(tty("/dev/ttyUSB1"), 2, 1));
        Ok(())
    })
    .unwrap();
    keep_again_at(&only_a, &old, Some(&p)).unwrap();
    let store = StandStore::load_from(&p).unwrap();
    let kept: Vec<&ControllerKey> = store.stands.iter().map(|s| &s.controller).collect();
    assert_eq!(kept, [&new_key, &new_key, &tty("/dev/ttyUSB1")]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_paired_stand_goes_by_its_station_and_a_free_one_by_its_letter() {
    // #3260: a station's stand is named by the station, whatever letter a
    // look gave it; a stand no station has keeps that letter.
    assert_eq!(called(Some("Station 1"), "Stand B"), "Station 1's stand");
    assert_eq!(called(Some("Bench"), "Kept Stand"), "Bench's stand");
    assert_eq!(called(None, "Stand B"), "Stand B");
    assert_eq!(THIS_STATIONS_STAND, "This station's stand");
}
