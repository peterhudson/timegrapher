//! A saved take corrected by the clock timed in its own USB port, read from
//! the user's store. One test, because it sets `TIMEGRAPHER_CONFIG_DIR`
//! for the whole process.

use std::fs;
use timegrapher_core::clockstore::{sidecar_path, ClockStore, DeviceClock};
use timegrapher_core::take;

/// A take made in one of two USB ports has that port's clock when it is
/// opened, though the two cards' names were swapped before the clocks were
/// timed (#4164, #4171). One that had a twin and says no port has neither.
#[test]
fn a_take_has_the_clock_of_the_port_it_was_made_in() {
    let root = std::env::temp_dir().join(format!("tg-stored-clock-port-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let config = root.join("config");
    fs::create_dir_all(&config).unwrap();
    std::env::set_var("TIMEGRAPHER_CONFIG_DIR", &config);
    let port = |n: u8| Some(format!("alsa:usb:1-{n},DEV=0"));
    let card = |n: u8| Some(format!("alsa:hw:CARD=Device_{n},DEV=0"));
    let mut store = ClockStore::default();
    for (p, c, ppm) in [(1, 2, 20.0), (2, 1, -30.0)] {
        let clock = DeviceClock {
            device: "USB Mic".into(),
            id: card(c),
            port: port(p),
            ppm,
            ppm_sd: Some(0.1),
            span_s: 1200.0,
            measured_utc: "2026-12-25T03:00:00Z".into(),
            source: "measure".into(),
        };
        store.keep(clock, true);
    }
    store.save_to(&config.join("clocks.json")).unwrap();
    let corrected = |id: Option<String>, port: Option<String>| {
        let session = serde_json::json!({
            "device": "USB Mic", "device_id": id, "device_twin": true, "device_port": port,
        });
        fs::write(root.join("session.json"), session.to_string()).unwrap();
        let file = root.join("001.wav");
        take::stored_correction(&file).unwrap().map(|d| d.ppm)
    };
    assert_eq!(corrected(card(1), port(1)), Some(20.0));
    assert_eq!(corrected(card(2), port(2)), Some(-30.0));
    assert_eq!(corrected(card(1), None), None);
    // The same from the file `doctor --save` writes beside its sound.
    let file = root.join("alone.wav");
    let beside = |port: Option<String>| {
        let device = serde_json::json!({
            "id": card(1), "name": "USB Mic", "port": port, "twin": true,
        });
        let doc = serde_json::json!({"recording": {"source": {"device": device}}});
        fs::write(sidecar_path(&file), doc.to_string()).unwrap();
        take::stored_correction(&file).unwrap().map(|d| d.ppm)
    };
    assert_eq!([beside(port(1)), beside(None)], [Some(20.0), None]);
    // A clock kept before there were ports is no one's of two alike, whether
    // the take says its port or not (#4501); one with no twin has it.
    let mut old = ClockStore::default();
    old.set(DeviceClock {
        port: None,
        ..store.devices[0].clone()
    });
    old.save_to(&config.join("clocks.json")).unwrap();
    for p in [port(1), None] {
        assert_eq!(corrected(card(2), p), None);
    }
    let alone = serde_json::json!({"device": "USB Mic", "device_id": card(2)});
    fs::write(root.join("session.json"), alone.to_string()).unwrap();
    let kept = take::stored_correction(&root.join("001.wav")).unwrap();
    assert_eq!(kept.map(|d| d.ppm), Some(20.0));
    let _ = fs::remove_dir_all(&root);
}
