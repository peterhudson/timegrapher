//! Whether a stand still holds the watch where it was turned (#3658), read
//! on a simulated controller (`OTG_SIM_STAND`), in a process of its own so
//! the variable reaches no other test.

use timegrapher_core::session::Position;
use timegrapher_core::stand::bench::Bench;
use timegrapher_core::stand::pairing;
use timegrapher_core::stand::turn::Turner;
use timegrapher_core::{position_names::PositionNames, stop::Stop};

#[test]
fn a_stand_still_holds_a_position_until_a_servo_is_turned_past_2_degrees() {
    let config = std::env::temp_dir().join(format!("otg-still-at-{}", std::process::id()));
    std::fs::create_dir_all(&config).unwrap();
    std::env::set_var("TIMEGRAPHER_CONFIG_DIR", &config);
    std::env::set_var("OTG_SIM_STAND", "1");
    std::env::set_var("OTG_STAND_NO_USB", "1");
    let id = pairing::find().stands[0].id.clone();
    let h3 = Stop::Position(Position::H3);
    assert!(Turner::still_at(&id, &h3).is_err(), "not set up");
    // Set up: rotation on bus ID 2 and tilt on 1, both at 0° on 2048.
    let servo = |id: u8, deg: f64| {
        format!(
            r#"{{"bus_id":{id},"direction":"forward","zero":2048,"limits_deg":[-{deg},{deg}]}}"#
        )
    };
    let store = format!(
        r#"{{"schema":"timegrapher.stands/1","stands":[{{"controller":{{"sim":1}},"rotation":{},"tilt":{}}}]}}"#,
        servo(2, 150.0),
        servo(1, 95.0)
    );
    std::fs::write(config.join("stands.json"), store).unwrap();
    assert_eq!(Turner::still_at(&id, &h3), Ok(false), "not turned there");
    let mut t = Turner::open(&id, Default::default(), PositionNames::default()).unwrap();
    t.confirm();
    t.turn(Position::H3).unwrap();
    drop(t);
    assert_eq!(Turner::still_at(&id, &h3), Ok(true));
    // Each servo in turn, off by 1° and then by 4°, and put back.
    for bus_id in [1, 2] {
        for (step, held) in [(1.0, true), (3.0, false), (-4.0, true)] {
            Bench::open(Some("sim:1"))
                .unwrap()
                .jog(bus_id, step)
                .unwrap();
            assert_eq!(Turner::still_at(&id, &h3), Ok(held), "{bus_id} {step}");
        }
    }
    std::env::remove_var("OTG_SIM_STAND");
    assert!(Turner::still_at(&id, &h3).is_err(), "not connected");
    let _ = std::fs::remove_dir_all(config);
}
