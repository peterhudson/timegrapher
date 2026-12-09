//! The stand store: identity, what Set Up keeps, checks on load, and
//! writes that keep the file whole.

use std::fs;
use std::path::PathBuf;

use super::*;
use crate::stand::geometry::Reading;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-stands-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

fn urt2() -> ControllerKey {
    ControllerKey::Serial("5A7B012345".into())
}

/// The prototype: rotation servo on bus ID 2, tilt on 1, set up.
fn set_up() -> StandSettings {
    let mut s = StandSettings::new(urt2(), 2, 1);
    s.rotation.direction = Some(Direction::Forward);
    s.rotation.zero = Some(2048);
    s.rotation.limits_deg = Some([-45.0, 300.0]);
    s.tilt.direction = Some(Direction::Reversed);
    s.tilt.zero = Some(1024);
    s.tilt.limits_deg = Some([-95.0, 95.0]);
    s
}

#[test]
fn a_stand_is_its_controller_and_both_bus_ids_whichever_role_each_has() {
    let a = StandSettings::new(urt2(), 2, 1);
    let swapped = StandSettings::new(urt2(), 1, 2);
    assert_eq!(a.id(), swapped.id());
    assert_eq!(a.id().bus_ids, [1, 2]);
    assert_ne!(a.id(), StandSettings::new(urt2(), 2, 3).id());
    assert_ne!(
        a.id(),
        StandSettings::new(ControllerKey::Port("/dev/ttyACM0".into()), 2, 1).id()
    );
}

#[test]
fn the_geometry_is_there_only_once_set_up_is_done() {
    let mut s = set_up();
    let stand = s.stand().expect("set up");
    // The rest pose reads 0 on both servos.
    assert!(stand
        .plan(1024, 2048, crate::session::Position::H12)
        .is_ok());
    assert_eq!(
        s.rotation.axis(Role::Rotation).unwrap().reading(2048),
        Reading::Inside { deg: 0.0 }
    );
    s.tilt.zero = None;
    assert!(s.stand().is_none());
    let mut s = set_up();
    s.rotation.direction = None;
    assert!(s.stand().is_none());
    let mut s = set_up();
    s.rotation.limits_deg = None;
    assert!(s.stand().is_none());
}

#[test]
fn set_axis_keeps_a_centred_zero() {
    let mut s = set_up();
    let axis = s.rotation.axis(Role::Rotation).unwrap();
    let moved = axis.recentred(2048, 1000);
    s.rotation.set_axis(&moved);
    assert_eq!(s.rotation.zero, Some(1000));
    assert_eq!(s.rotation.axis(Role::Rotation), Some(moved));
}

#[test]
fn a_taught_position_is_kept_once() {
    use crate::session::Position;
    let mut s = set_up();
    s.teach(Position::CH, 3000, 2048);
    s.teach(Position::H3, 2048, 3072);
    s.teach(Position::CH, 3010, 2050);
    assert_eq!(s.taught.len(), 2);
    let du = s.taught(Position::CH).unwrap();
    assert_eq!((du.tilt, du.rotation), (3010, 2050));
    assert_eq!(du.position, "CH");
    assert!(s.taught(Position::CB).is_none());
}

#[test]
fn a_store_is_written_whole_and_read_back() {
    let d = scratch("round");
    let p = d.join(STORE_FILE);
    assert_eq!(StandStore::load_from(&p).unwrap(), StandStore::default());
    let (n, written) = StandStore::update_at(&p, |s| {
        s.set(set_up());
        s.set(StandSettings::new(ControllerKey::Sim(1), 2, 1));
        Ok(s.stands.len())
    })
    .unwrap();
    assert_eq!(n, 2);
    assert_eq!(StandStore::load_from(&p).unwrap(), written);
    // No file of a write is left beside it.
    let names: Vec<_> = fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from(STORE_FILE)]);
    let text = fs::read_to_string(&p).unwrap();
    assert!(
        text.contains("\"schema\": \"timegrapher.stands/1\""),
        "{text}"
    );
    assert!(text.contains("\"serial\": \"5A7B012345\""), "{text}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn setting_a_stand_again_replaces_it_and_remove_forgets_it() {
    let mut store = StandStore::default();
    store.set(StandSettings::new(urt2(), 2, 1));
    store.set(set_up());
    assert_eq!(store.stands.len(), 1);
    assert_eq!(store.get(&set_up().id()), Some(&set_up()));
    assert!(store.remove(&StandId::new(urt2(), 1, 2)));
    assert!(!store.remove(&StandId::new(urt2(), 1, 2)));
    assert!(store.stands.is_empty());
}

#[test]
fn a_change_that_fails_its_check_leaves_the_file_as_it_was() {
    let d = scratch("refused");
    let p = d.join(STORE_FILE);
    StandStore::update_at(&p, |s| {
        s.set(set_up());
        Ok(())
    })
    .unwrap();
    let before = fs::read(&p).unwrap();
    let refused = StandStore::update_at(&p, |s| {
        s.stands[0].tilt.limits_deg = Some([-180.0, 179.0]);
        Ok(())
    });
    assert!(refused.unwrap_err().contains("tilt servo"));
    let failed = StandStore::update_at(&p, |_| Err::<(), _>("no".into()));
    assert_eq!(failed.unwrap_err(), "no");
    assert_eq!(fs::read(&p).unwrap(), before);
    let _ = fs::remove_dir_all(&d);
}

/// A change that breaks one of the store's rules.
type Breaker = Box<dyn Fn(&mut StandStore)>;

#[test]
fn a_store_that_breaks_a_rule_is_refused_on_load() {
    let cases: Vec<(&str, Breaker)> = vec![
        (
            "schema",
            Box::new(|s| s.schema = "timegrapher.stands/9".into()),
        ),
        (
            "share bus ID",
            Box::new(|s| s.stands[0].tilt.bus_id = s.stands[0].rotation.bus_id),
        ),
        ("bus ID 254", Box::new(|s| s.stands[0].tilt.bus_id = 254)),
        ("zero", Box::new(|s| s.stands[0].rotation.zero = Some(4096))),
        (
            "limits",
            Box::new(|s| s.stands[0].rotation.limits_deg = Some([10.0, 10.0])),
        ),
        (
            "not a position",
            Box::new(|s| {
                s.stands[0].taught.push(Taught {
                    position: "sideways".into(),
                    tilt: 0,
                    rotation: 0,
                })
            }),
        ),
        (
            "taught twice",
            Box::new(|s| {
                let t = Taught {
                    position: "CH".into(),
                    tilt: 0,
                    rotation: 0,
                };
                s.stands[0].taught = vec![
                    t.clone(),
                    Taught {
                        position: "du".into(),
                        ..t
                    },
                ];
            }),
        ),
        (
            "outside one turn",
            Box::new(|s| {
                s.stands[0].taught.push(Taught {
                    position: "CB".into(),
                    tilt: 4096,
                    rotation: 0,
                })
            }),
        ),
        (
            "two stands",
            Box::new(|s| s.stands.push(StandSettings::new(urt2(), 1, 2))),
        ),
    ];
    let d = scratch("rules");
    let p = d.join(STORE_FILE);
    fs::create_dir_all(&d).unwrap();
    for (want, break_it) in cases {
        let mut store = StandStore::default();
        store.set(set_up());
        break_it(&mut store);
        fs::write(&p, serde_json::to_string(&store).unwrap()).unwrap();
        let e = StandStore::load_from(&p).unwrap_err();
        assert!(e.contains(want), "{want}: {e}");
    }
    // A field no version wrote is refused too, not dropped on the next save.
    fs::write(
        &p,
        r#"{"schema":"timegrapher.stands/1","stands":[],"extra":1}"#,
    )
    .unwrap();
    assert!(StandStore::load_from(&p).is_err());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn the_store_sits_beside_the_clock_store() {
    let (Some(stands), Some(clocks)) = (path(), crate::clockstore::path()) else {
        return;
    };
    assert_eq!(stands.parent(), clocks.parent());
    assert_eq!(stands.file_name().unwrap(), STORE_FILE);
}

/// Set Ups saved at the same moment (the app and `timegrapher stand`, or
/// two copies of the app) all keep their stands: each change is read,
/// made and written under the store's lock (Felix 32 on #3034).
#[test]
fn stands_saved_at_once_are_all_kept() {
    let d = scratch("at-once");
    let p = d.join(STORE_FILE);
    let start = std::sync::Barrier::new(16);
    std::thread::scope(|scope| {
        for t in 0..16u8 {
            let (p, start) = (&p, &start);
            scope.spawn(move || {
                start.wait();
                for k in 0..5u8 {
                    StandStore::update_at(p, |s| {
                        let key = ControllerKey::Port(format!("/dev/ttyACM{t}"));
                        s.set(StandSettings::new(key, 2 * k + 1, 2 * k + 2));
                        Ok(())
                    })
                    .unwrap();
                }
            });
        }
    });
    let s = StandStore::load_from(&p).unwrap();
    assert_eq!(s.stands.len(), 80);
    let names: Vec<_> = fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from(STORE_FILE)]);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_servo_belongs_to_one_stand() {
    // One board driving four servos is two stands; two stands sharing a
    // servo is refused, on load and on a change.
    let mut two = StandStore::default();
    two.set(StandSettings::new(urt2(), 2, 1));
    two.set(StandSettings::new(urt2(), 4, 3));
    assert!(two.validate().is_ok());
    let mut shared = two.clone();
    shared.set(StandSettings::new(urt2(), 3, 2));
    let e = shared.validate().unwrap_err();
    assert!(e.contains("share bus ID"), "{e}");
    // The same IDs on another controller are another servo.
    let mut other = two.clone();
    other.set(StandSettings::new(ControllerKey::Sim(1), 3, 2));
    assert!(other.validate().is_ok());
    let d = scratch("shared");
    let p = d.join(STORE_FILE);
    StandStore::update_at(&p, |s| {
        *s = two.clone();
        Ok(())
    })
    .unwrap();
    let refused = StandStore::update_at(&p, |s| {
        s.set(StandSettings::new(urt2(), 3, 2));
        Ok(())
    });
    assert!(refused.unwrap_err().contains("share bus ID"));
    fs::write(&p, serde_json::to_string(&shared).unwrap()).unwrap();
    assert!(StandStore::load_from(&p)
        .unwrap_err()
        .contains("share bus ID"));
    let _ = fs::remove_dir_all(&d);
}
