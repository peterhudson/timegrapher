//! Pairing end to end on simulated controllers (`OTG_SIM_STAND`), in a
//! process of its own so the variable reaches no other test: the stands
//! found, a wiggle of one, a wiggle of one not connected, and one with
//! the stands' settings unreadable.

use timegrapher_core::stand::pairing;

#[test]
fn simulated_stands_are_found_and_one_wiggles() {
    let config = std::env::temp_dir().join(format!("otg-stand-pairing-{}", std::process::id()));
    std::env::set_var("TIMEGRAPHER_CONFIG_DIR", &config);
    std::env::set_var("OTG_SIM_STAND", "2");
    let found = pairing::find();
    let sims: Vec<_> = found
        .stands
        .iter()
        .filter(|s| s.detail.starts_with("Simulated controller"))
        .collect();
    assert_eq!(sims.len(), 2, "{found:?}");
    assert_eq!(
        sims[0].detail,
        "Simulated controller 1, servos on bus IDs 1 and 2"
    );
    assert!(sims.iter().all(|s| !s.set_up));
    pairing::wiggle(&sims[1].id).expect("wiggles");
    // Simulated controller 2 gone: the stand kept for it isn't connected.
    std::env::set_var("OTG_SIM_STAND", "1");
    let e = pairing::wiggle(&sims[1].id).unwrap_err();
    assert_eq!(e.words, "the stand's controller isn't connected");
    assert_eq!(e.detail, "Simulated controller 2 isn't connected");
    // Before any look, a stand kept is connected by its controller alone.
    let kept = [sims[0].id.clone(), sims[1].id.clone()];
    let connected = pairing::connected(&kept);
    assert_eq!(connected.len(), 1);
    assert_eq!(connected[0].id, sims[0].id);
    // Nothing was written to the stands' settings.
    assert!(!config.join("stands.json").exists());
    // The stands' settings unreadable: a wiggle says so in a few words.
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("stands.json"), "{ not json").unwrap();
    let e = pairing::wiggle(&sims[0].id).unwrap_err();
    assert_eq!(e.words, "the stands' settings can't be read");
    assert!(e.detail.contains("stands.json"), "{e:?}");
    let found = pairing::find();
    assert!(found
        .notes
        .contains(&"The stands' settings can't be read.".to_string()));
    assert!(found.faults[0].contains("stands.json"), "{found:?}");
    std::fs::remove_file(config.join("stands.json")).unwrap();
    let _ = std::fs::remove_dir_all(config);
}
