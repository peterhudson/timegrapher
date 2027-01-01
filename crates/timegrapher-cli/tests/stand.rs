//! `timegrapher stand` on simulated controllers (`OTG_SIM_STAND`): each
//! process gets its own simulated stand, servos at count 2048, so every
//! check here is one command. The stand store is a settings folder of the
//! test's own. `OTG_STAND_NO_USB` leaves out any real board plugged into
//! the computer running the tests (the CI workstation has the bench
//! stand's), so "the only controller" means the simulated one.
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Command, Output};

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("otg-stand-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Fixture(root)
    }

    /// A stand set up on simulated controller 1: rotation on bus ID 2 and
    /// tilt on 1, both at 0° on count 2048.
    fn with_stand(self) -> Self {
        self.stand_with(2048, 95.0)
    }

    /// The stand above with the tilt's zero count, and its limit either way.
    fn stand_with(self, tilt_zero: u16, tilt_limit: f64) -> Self {
        let servo = |id: u8, zero: u16, low: f64, high: f64| json!({"bus_id": id, "direction": "forward", "zero": zero, "limits_deg": [low, high]});
        let store = json!({
            "schema": "timegrapher.stands/1",
            "stands": [{
                "controller": {"sim": 1},
                "rotation": servo(2, 2048, -150.0, 150.0),
                "tilt": servo(1, tilt_zero, -tilt_limit, tilt_limit),
            }],
        });
        std::fs::write(
            self.0.join("stands.json"),
            serde_json::to_vec_pretty(&store).unwrap(),
        )
        .unwrap();
        self
    }

    fn kept(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.0.join("stands.json")).unwrap()).unwrap()
    }

    fn run(&self, sims: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .env("TIMEGRAPHER_CONFIG_DIR", &self.0)
            .env("OTG_SIM_STAND", sims)
            .env("OTG_STAND_NO_USB", "1")
            .arg("stand")
            .args(args)
            .output()
            .unwrap()
    }

    fn json(&self, sims: &str, args: &[&str]) -> Value {
        let mut all = args.to_vec();
        all.push("--json");
        let out = self.run(sims, &all);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn list_says_whether_each_controller_reports_a_serial_number() {
    let f = Fixture::new("list").with_stand();
    let doc = f.json("2", &["list"]);
    assert_eq!(doc["schema"], "timegrapher.stand/2");
    assert_eq!(doc["action"], "list");
    let c = doc["controllers"].as_array().unwrap();
    // Real USB boards may be listed first on a machine that has them.
    let sims: Vec<&Value> = c.iter().filter(|c| c["known_by"] == "simulated").collect();
    assert_eq!(sims.len(), 2);
    assert_eq!(sims[0]["port"], "sim:1");
    assert!(sims[0]["serial_number"].is_null());
    assert_eq!(
        sims[0]["stands"],
        json!([{"rotation_bus_id": 2, "tilt_bus_id": 1, "set_up": true}])
    );
    assert_eq!(sims[1]["stands"], json!([]));
}

/// A Match stopped part way can leave a servo's seam inside its limits:
/// the app says that stand isn't set up, and so does `list` (#3614). Here
/// the tilt's count 0 is at -60°, inside its -95° to +95°.
#[test]
fn list_says_a_stand_with_a_seam_inside_its_limits_is_not_set_up() {
    let f = Fixture::new("list-seam").stand_with(683, 95.0);
    let doc = f.json("1", &["list"]);
    let c = doc["controllers"].as_array().unwrap();
    let sim = c.iter().find(|c| c["port"] == "sim:1").unwrap();
    assert_eq!(sim["stands"][0]["set_up"], false);
    let text = f.run("1", &["list"]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("tilt servo bus ID 1, not set up"), "{text}");
}

/// That stand, which the app won't turn, `move` won't turn either, and
/// `read` says it isn't set up (#3830). Each angle asked for is inside its
/// limits, on this side of the seam.
#[test]
fn a_stand_the_list_calls_not_set_up_does_not_move() {
    let f = Fixture::new("move-seam").stand_with(1024, 95.0);
    let read = f.json("1", &["read"]);
    for servo in read["servos"].as_array().unwrap() {
        assert_eq!(servo["set_up"], false, "{servo}");
    }
    assert_eq!(read["servos"][0]["angle_deg"], 90.0);
    let out = f.run("1", &["move", "--tilt", "80", "--rotation", "10"]);
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("is set up: match it in Set Up"), "{e}");
}

#[test]
fn read_gives_each_servo_its_role_and_angle_and_moves_nothing() {
    let f = Fixture::new("read").with_stand();
    let doc = f.json("1", &["read"]);
    let s = doc["servos"].as_array().unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0]["bus_id"], 1);
    assert_eq!(s[0]["role"], "tilt");
    assert_eq!(s[1]["role"], "rotation");
    assert_eq!(s[1]["raw"], 2048);
    assert_eq!(s[1]["angle_deg"], 0.0);
    assert_eq!(s[1]["torque_on"], false);
}

/// `read --every --for` logs the same servos on a fixed schedule: one
/// document a line, 0, 50, ... 200 ms, so five reads however long each
/// takes, each with its time since the first (#3199).
#[test]
fn read_every_logs_one_line_a_read_on_the_schedule() {
    let f = Fixture::new("read-log").with_stand();
    let out = f.run("1", &["read", "--every", "50", "--for", "0.2", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let docs: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(docs.len(), 5);
    let ms: Vec<u64> = docs
        .iter()
        .map(|d| d["elapsed_ms"].as_u64().unwrap())
        .collect();
    assert_eq!(ms[0], 0);
    for (k, (d, t)) in docs.iter().zip(&ms).enumerate() {
        assert_eq!(d["action"], "read");
        assert!(*t >= 50 * k as u64, "{ms:?}");
        assert_eq!(d["servos"][1]["raw"], 2048);
        assert_eq!(d["servos"][1]["role"], "rotation");
    }
    let text = f.run("1", &["read", "--every", "50", "--for", "0.05"]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.starts_with("+0.000 s\n"), "{text}");
    assert_eq!(text.matches("rotation servo at").count(), 2, "{text}");
}

#[test]
fn read_every_needs_for_and_a_period_in_range() {
    let f = Fixture::new("read-log-usage");
    for args in [
        &["read", "--every", "20"][..],
        &["read", "--for", "1"],
        &["read", "--every", "0", "--for", "1"],
        &["read", "--every", "60001", "--for", "1"],
        &["read", "--every", "20", "--for", "3601"],
    ] {
        assert_eq!(f.run("1", args).status.code(), Some(2), "{args:?}");
    }
}

/// The longest period and span each flag allows are taken: a read every
/// minute for an hour starts, its first line at once; the test stops it
/// there (#3199).
#[test]
fn read_every_takes_the_longest_period_and_span() {
    let f = Fixture::new("read-log-edges").with_stand();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", &f.0)
        .env("OTG_SIM_STAND", "1")
        .env("OTG_STAND_NO_USB", "1")
        .args([
            "stand", "read", "--every", "60000", "--for", "3600", "--json",
        ])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(child.stdout.take().unwrap()),
        &mut first,
    )
    .unwrap();
    let _ = child.kill();
    let _ = child.wait();
    let doc: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(doc["elapsed_ms"], 0);
}

#[test]
fn move_by_position_turns_the_rotation_servo_and_ends_torque_off() {
    let f = Fixture::new("move").with_stand();
    let doc = f.json("1", &["move", "9H"]);
    assert_eq!(doc["position"], "9H");
    let m = doc["moves"].as_array().unwrap();
    let rot = m.iter().find(|m| m["role"] == "rotation").unwrap();
    assert_eq!(rot["moved"], true);
    let a = rot["angle_deg"].as_f64().unwrap();
    assert!((a.abs() - 90.0).abs() < 0.1, "{a}");
    // Each command's simulated stand starts again at count 2048.
    let text = f.run("1", &["move", "--tilt", "30"]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.contains("(tilt servo)") && text.contains("torque off"),
        "{text}"
    );
}

#[test]
fn a_move_out_of_reach_is_an_error_and_a_missing_target_a_usage_error() {
    let f = Fixture::new("reach").with_stand();
    let out = f.run("1", &["move", "--tilt", "120"]);
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("outside the tilt servo's limits"), "{e}");
    // Whole turns are not taken off a typed angle (#3473).
    for (axis, deg) in [("--tilt", "400"), ("--tilt", "355"), ("--rotation", "720")] {
        let out = f.run("1", &["move", axis, deg]);
        assert_eq!(out.status.code(), Some(1), "{axis} {deg}: {out:?}");
        let e = String::from_utf8_lossy(&out.stderr);
        assert!(e.contains(&format!("{deg}.0° is outside the")), "{e}");
    }
    assert_eq!(f.run("1", &["move"]).status.code(), Some(2));
    assert_eq!(
        f.run("1", &["move", "DU", "--tilt", "5"]).status.code(),
        Some(2)
    );
    assert_eq!(f.run("1", &["move", "sideways"]).status.code(), Some(2));
    assert_eq!(
        f.run("1", &["jog", "--id", "2", "nan"]).status.code(),
        Some(2)
    );
}

#[test]
fn a_jog_of_a_servo_not_set_up_is_one_small_step() {
    let f = Fixture::new("jog");
    let doc = f.json("1", &["jog", "--id", "2", "-5"]);
    assert_eq!(doc["moves"][0]["from_raw"], 2048);
    assert_eq!(doc["moves"][0]["to_raw"], 1991);
    assert!(doc["moves"][0]["role"].is_null());
    let out = f.run("1", &["jog", "--id", "2", "40"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("at most"));
}

#[test]
fn set_bus_id_carries_the_stand_with_its_servo() {
    let f = Fixture::new("rename").with_stand();
    let doc = f.json("1", &["set-bus-id", "2", "7"]);
    assert_eq!(doc["store_updated"], true);
    let kept: Value =
        serde_json::from_slice(&std::fs::read(f.0.join("stands.json")).unwrap()).unwrap();
    assert_eq!(kept["stands"][0]["rotation"]["bus_id"], 7);
    assert_eq!(kept["stands"][0]["rotation"]["zero"], 2048);
}

#[test]
fn several_controllers_need_one_named() {
    let f = Fixture::new("several");
    let out = f.run("2", &["read"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--controller"));
    let doc = f.json("2", &["read", "--controller", "sim:2"]);
    assert_eq!(doc["controller"], "sim:2");
    assert_eq!(doc["input"]["controller"], "sim:2");
}

/// A second USB device beside a stand, a sensor or another board, can't be
/// told from a controller by listing it (#4810): what turns the stand kept,
/// or turns nothing, goes to that stand; what goes by a bare bus ID asks.
#[test]
fn a_second_device_beside_a_kept_stand_needs_no_name() {
    let f = Fixture::new("second").with_stand();
    let to_the_stand: [&[&str]; 4] = [
        &["read"],
        &["move", "--tilt", "10"],
        &["release"],
        &["wiggle"],
    ];
    for args in to_the_stand {
        assert_eq!(f.json("2", args)["controller"], "sim:1", "{args:?}");
    }
    let by_bus_id: [&[&str]; 3] = [
        &["jog", "--id", "1", "5"],
        &["set-bus-id", "1", "7"],
        &["wiggle", "--id", "2"],
    ];
    for args in by_bus_id {
        let out = f.run("2", args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let e = String::from_utf8_lossy(&out.stderr);
        assert!(e.contains("--controller (sim:1, sim:2)"), "{args:?}: {e}");
    }
    // The other one named is the other one opened.
    let doc = f.json("2", &["read", "--controller", "sim:2"]);
    assert_eq!(doc["controller"], "sim:2");
}

#[test]
fn wiggle_and_release_end_with_the_torque_off() {
    let f = Fixture::new("wiggle").with_stand();
    let doc = f.json("1", &["wiggle"]);
    assert_eq!(doc["wiggles"], 1);
    let m = doc["moves"].as_array().unwrap();
    assert_eq!(m[0]["bus_id"], 2);
    assert_eq!(m[1]["to_raw"], 2048);
    let doc = f.json("1", &["release", "--id", "1", "--id", "2"]);
    assert_eq!(doc["released"], json!([1, 2]));
}

#[test]
fn an_unreadable_stands_file_still_lets_release_list_and_read_work() {
    let f = Fixture::new("unreadable");
    std::fs::write(f.0.join("stands.json"), b"{\"schema\": \"timegrapher.st").unwrap();
    let released = f.json("1", &["release"]);
    assert_eq!(released["released"], json!([1, 2]));
    let listed = f.json("1", &["list"]);
    assert!(listed["store_error"].is_string(), "{listed}");
    let read = f.json("1", &["read"]);
    assert!(read["store_error"].is_string(), "{read}");
    let out = f.run("1", &["jog", "--id", "1", "5"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("can't read the stands' settings"), "{err}");
    let out = f.run("1", &["set-bus-id", "1", "3"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("kept in step"), "{err}");
    assert!(
        !err.contains("move"),
        "a bus ID change moves nothing: {err}"
    );
}

/// Plan #3198: a store written while turns were counted still opens, its
/// cable winds dropped: a move goes ahead with nothing asked, and `read`
/// carries no cable wind.
#[test]
fn a_store_with_cable_winds_still_moves() {
    let f = Fixture::new("old-winds").with_stand();
    let path = f.0.join("stands.json");
    let mut store = f.kept();
    store["stands"][0]["rotation"]["wind_counts"] = json!(0);
    store["stands"][0]["rotation"]["wind"] = json!("kept");
    store["stands"][0]["tilt"]["not_known_why"] = json!("never_set");
    store["stands"][0]["reach_deg"] = json!([340.0, 340.0]);
    std::fs::write(&path, serde_json::to_vec_pretty(&store).unwrap()).unwrap();
    let doc = f.json("1", &["move", "9H"]);
    assert_eq!(doc["position"], "9H");
    let doc = f.json("1", &["read"]);
    for row in doc["servos"].as_array().unwrap() {
        assert!(row.get("cable_wind").is_none(), "{row}");
    }
}

/// The tilt reads +90° (its zero 1024 counts below 2048), in the gap
/// past its +60° limit, its seam in that gap too: today's Outside. A move is refused and points the
/// jog back toward the nearer limit, and a jog back stops there, never
/// running on through (Norm 192's tilt ruling, test 3).
#[test]
fn a_tilt_in_the_gap_is_outside_and_a_jog_goes_back_to_the_nearer_limit() {
    let f = Fixture::new("tilt-gap").stand_with(1024, 60.0);
    let out = f.run("1", &["move", "--tilt", "30"]);
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(
        e.contains("outside its limits") && e.contains("limit at +60°"),
        "{e}"
    );
    let doc = f.json("1", &["jog", "--id", "1", "-40"]);
    let a = doc["moves"][0]["angle_deg"].as_f64().unwrap();
    assert!((a - 60.0).abs() < 0.1, "stopped at the nearer limit: {a}");
}
