//! Find stopped by the E-STOP (#3417) on a simulated controller
//! (`OTG_SIM_STAND`), in a process of its own so the variable reaches no
//! other test: stopped in the quiet before the first wiggle, nothing
//! moves; stopped while the stand wiggles, it stops there, its torque off.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use timegrapher_core::audio::{write_wav, Audio};
use timegrapher_core::stand::bench::Bench;
use timegrapher_core::stand::find_run::{find_stand, FindFault};
use timegrapher_core::stand::pairing::{self, WiggleFault};
use timegrapher_core::stand::turn::Turner;
use timegrapher_core::{capture, position_names::PositionNames};

/// Each servo's count, and whether its torque is on, as read.
fn servos() -> Vec<(String, String)> {
    let read = (Bench::open(Some("sim:1")).unwrap())
        .read(&[1, 2], false)
        .unwrap();
    let fact = |s: &timegrapher_core::stand::bench::ServoRow, name: &str| {
        let f = s.facts().into_iter().find(|(n, _)| *n == name);
        f.unwrap().1
    };
    (read.servos().iter())
        .map(|s| (fact(s, "Count"), fact(s, "Torque")))
        .collect()
}

#[test]
fn find_stopped_moves_nothing_more_and_leaves_the_torque_off() {
    let config = std::env::temp_dir().join(format!("otg-find-stop-{}", std::process::id()));
    std::fs::create_dir_all(&config).unwrap();
    std::env::set_var("TIMEGRAPHER_CONFIG_DIR", &config);
    std::env::set_var("OTG_SIM_STAND", "1");
    std::env::set_var("OTG_STAND_NO_USB", "1");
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
    let wav = config.join("mic.wav");
    let quiet = Audio {
        samples: vec![0.0; 8000 * 30],
        sample_rate: 8000,
    };
    write_wav(&wav, &quiet).unwrap();

    let id = pairing::find().stands[0].id.clone();
    let turner = || Turner::open(&id, Default::default(), PositionNames::default()).unwrap();
    turner().confirm();
    let before = servos();
    // Find, stopped `after` it began: its answer, and how long it took to
    // end after that.
    let stopped = |after: f64| {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let esc = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs_f64(after));
            flag.store(true, Ordering::SeqCst);
            Instant::now()
        });
        let got = find_stand(&id, &["mic"], &stop, |_| capture::replay_file(&wav));
        (got, esc.join().unwrap().elapsed())
    };
    let fault = |detail: &str, got| match got {
        Err(FindFault::Wiggle(WiggleFault { detail: d, .. })) => {
            assert!(d.contains(detail), "{d}")
        }
        got => panic!("{got:?}"),
    };

    let (got, late) = stopped(1.0);
    fault("before it moved", got);
    assert!(late < Duration::from_secs(1), "{late:?}");
    assert_eq!(servos(), before, "nothing moved");
    assert!(turner().confirmed(), "it is where it was");

    // The quiet is 4.5 s, then four wiggles.
    let (got, late) = stopped(5.0);
    fault("was stopped before it arrived", got);
    assert!(late < Duration::from_secs(2), "{late:?}");
    let left = servos();
    assert!(left.iter().all(|(_, torque)| torque == "off"), "{left:?}");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(servos(), left, "it moves no more");
    assert!(!turner().confirmed(), "asked about before it next turns");
    let _ = std::fs::remove_dir_all(config);
}
