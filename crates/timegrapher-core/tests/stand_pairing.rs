//! Pairing end to end on simulated controllers (`OTG_SIM_STAND`), in a
//! process of its own so the variable reaches no other test: the stands
//! found, a wiggle of one, and a wiggle of one not connected.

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
        .filter(|s| s.detail.starts_with("simulated controller"))
        .collect();
    assert_eq!(sims.len(), 2, "{found:?}");
    assert_eq!(
        sims[0].detail,
        "simulated controller 1, servos on bus IDs 1 and 2"
    );
    assert!(sims.iter().all(|s| !s.set_up));
    pairing::wiggle(&sims[1].id).expect("wiggles");
    // Simulated controller 2 gone: the stand kept for it isn't connected.
    std::env::set_var("OTG_SIM_STAND", "1");
    let e = pairing::wiggle(&sims[1].id).unwrap_err();
    assert_eq!(e, "its simulated controller 2 isn't connected");
    // Nothing was written to the stands' settings.
    assert!(!config.join("stands.json").exists());
    let _ = std::fs::remove_dir_all(config);
}
