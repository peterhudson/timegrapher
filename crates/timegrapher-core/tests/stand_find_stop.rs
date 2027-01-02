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

/// How often a busy machine may be too slow for a stop to come when it is
/// meant to.
const TRIES: usize = 5;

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
    // Find, stopped `after` it began: its answer, how long it took in all,
    // and when the stop came, for a busy machine makes it late.
    let stopped = |after: f64| {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let began = Instant::now();
        let esc = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs_f64(after));
            flag.store(true, Ordering::SeqCst);
            began.elapsed()
        });
        let got = find_stand(&id, &["mic"], &stop, |_| capture::replay_file(&wav));
        (got, began.elapsed(), esc.join().unwrap())
    };
    // Why a wiggle was stopped; none once every one was made, whatever Find
    // then says of the sound.
    let detail = |got: &Result<_, FindFault>| match got {
        Err(FindFault::Wiggle(WiggleFault { detail, .. })) => Some(detail.clone()),
        _ => None,
    };
    // The quiet is 4.5 s, then four wiggles with three pauses of 0.5 s, so
    // Find moves nothing before 4.5 s and can't be done before 6 s.
    let (quiet, done) = (Duration::from_millis(4500), Duration::from_secs(6));

    // Stopped before the microphone has sent any sound, it says that.
    let unheard = |got: &Result<_, FindFault>| matches!(got, Err(FindFault::Listen { .. }));

    // Stopped in the quiet, it ends before the quiet could have, and moves
    // nothing. On a machine too busy to show it, it is tried again: so is a
    // stop that came only after the quiet, when the stand may have moved.
    let ended_early = (0..TRIES).any(|_| {
        turner().confirm();
        let before = servos();
        let (got, took, at) = stopped(0.5);
        if at >= quiet {
            return false;
        }
        assert_eq!(servos(), before, "nothing moved");
        assert!(turner().confirmed(), "it is where it was");
        let Some(detail) = detail(&got) else {
            assert!(unheard(&got), "stopped at {at:?}, it went on");
            return false;
        };
        assert!(detail.contains("before it moved"), "{detail}");
        took < quiet
    });
    assert!(ended_early, "it never ended in the quiet in {TRIES} tries");

    // Stopped among the wiggles. On a busy machine the stop can come before
    // the first or after the last: it is tried again.
    let part_way = (0..TRIES).any(|_| {
        turner().confirm();
        let (got, _, at) = stopped(5.0);
        let Some(detail) = detail(&got) else {
            assert!(at > done || unheard(&got), "stopped at {at:?}, it went on");
            return false;
        };
        detail.contains("was stopped before it arrived")
    });
    assert!(part_way, "never stopped part way in {TRIES} tries");
    let left = servos();
    assert!(left.iter().all(|(_, torque)| torque == "off"), "{left:?}");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(servos(), left, "it moves no more");
    assert!(!turner().confirmed(), "asked about before it next turns");
    let _ = std::fs::remove_dir_all(config);
}
