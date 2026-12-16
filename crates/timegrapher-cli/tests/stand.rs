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
    /// tilt on 1, both at 0° on count 2048, each servo's cable wind kept
    /// at 0 and the reach recorded (#3099: a stand's moves wait on its
    /// rotation's kept cable wind, Norm 192).
    fn with_stand(self) -> Self {
        self.stand_with(2048, Some(0), Some(0))
    }

    /// The stand above with the tilt's zero count and each servo's kept
    /// cable wind (counts from the zero; None: never set) given.
    fn stand_with(self, tilt_zero: u16, rotation: Option<i32>, tilt: Option<i32>) -> Self {
        let servo = |id: u8, zero: u16, low: f64, high: f64, wind: Option<i32>| {
            let mut s = json!({"bus_id": id, "direction": "forward", "zero": zero, "limits_deg": [low, high]});
            if let Some(w) = wind {
                s["wind_counts"] = json!(w);
                s["wind"] = json!("kept");
            }
            s
        };
        let store = json!({
            "schema": "timegrapher.stands/1",
            "stands": [{
                "controller": {"sim": 1},
                "rotation": servo(2, 2048, -150.0, 150.0, rotation),
                "tilt": servo(1, tilt_zero, -95.0, 95.0, tilt),
                "reach_deg": [340.0, 340.0],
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
    assert_eq!(doc["schema"], "timegrapher.stand/1");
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
    // Each command's simulated stand starts again at count 2048, where
    // the rotation's kept cable wind no longer agrees: keep it at 0 again.
    let f = f.with_stand();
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

/// The tilt reads +20° (count 2048 with its zero 228 counts below) and
/// its kept cable wind agrees; the rotation's is known: a move and a jog
/// go ahead with nothing asked (Norm 192's tilt ruling, test 1).
#[test]
fn a_tilt_kept_and_agreeing_lets_moves_go_ahead() {
    let f = Fixture::new("tilt-agrees").stand_with(1820, Some(0), Some(228));
    let doc = f.json("1", &["move", "9H"]);
    let rot = doc["moves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "rotation")
        .cloned()
        .unwrap();
    assert_eq!(rot["moved"], true);
    // Each command's simulated stand starts again at count 2048.
    let f = f.stand_with(1820, Some(0), Some(228));
    f.json("1", &["jog", "--id", "1", "5"]);
}

/// The tilt reads 40° from its kept cable wind, inside its limits: it is
/// placed by its reading, nothing is asked and the move goes ahead (test 2).
#[test]
fn a_tilt_reading_off_its_kept_wind_inside_its_limits_is_placed() {
    let f = Fixture::new("tilt-off").stand_with(2048, Some(0), Some(455));
    let doc = f.json("1", &["move", "--tilt", "30"]);
    let tilt = doc["moves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tilt")
        .cloned()
        .unwrap();
    assert_eq!(tilt["moved"], true);
    let kept = f.kept();
    let w = kept["stands"][0]["tilt"]["wind_counts"].as_i64().unwrap();
    assert!(
        (w - 341).abs() < 12,
        "the tilt's cable wind is kept where it read: {w}"
    );
}

/// The tilt reads +120° (its zero 1365 counts below 2048), in the gap
/// past its +95° limit: today's Outside. A move is refused and points the
/// jog back toward the nearer limit, and a jog back stops there, never
/// running on through (Norm 192's tilt ruling, test 3).
#[test]
fn a_tilt_in_the_gap_is_outside_and_a_jog_goes_back_to_the_nearer_limit() {
    let f = Fixture::new("tilt-gap").stand_with(683, Some(0), Some(0));
    let out = f.run("1", &["move", "--tilt", "30"]);
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(
        e.contains("outside its limits") && e.contains("limit at +95°"),
        "{e}"
    );
    let doc = f.json("1", &["jog", "--id", "1", "-40"]);
    let a = doc["moves"][0]["angle_deg"].as_f64().unwrap();
    assert!((a - 95.0).abs() < 0.1, "stopped at the nearer limit: {a}");
}

/// The rotation's cable wind never set, the tilt's fine: every move and
/// any unguarded rotation step is refused (Norm 192's tilt ruling, test 4).
/// The rotation still jogs a guarded step of at most 1°, so it can be
/// brought back to 6 down under power, and the tilt jogs as ever (Norm 201,
/// section 4); then `stand wind --at-6-down` makes it known.
#[test]
fn a_rotation_wind_not_known_refuses_every_move_until_it_is_said() {
    let f = Fixture::new("rot-unknown").stand_with(2048, None, Some(0));
    for args in [
        &["move", "9H"][..],
        &["move", "--tilt", "30"],
        &["wiggle", "--id", "2"],
    ] {
        let out = f.run("1", args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let e = String::from_utf8_lossy(&out.stderr);
        assert!(e.contains("timegrapher stand wind"), "{args:?}: {e}");
        assert!(e.contains("at most 1° a step"), "{args:?}: {e}");
        assert!(!e.contains("by hand"), "{args:?}: {e}");
    }
    let out = f.run("1", &["jog", "--id", "2", "5"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("at most 1°"));
    let doc = f.json("1", &["jog", "--id", "2", "-1"]);
    assert_eq!(doc["moves"][0]["moved"], true);
    f.json("1", &["jog", "--id", "1", "5"]);
    // The tilt wiggles as ever (Vernon 295 on #3143).
    f.json("1", &["wiggle", "--id", "1"]);
    // Only the rotation's row carries the cable wind.
    let doc = f.json("1", &["read"]);
    for row in doc["servos"].as_array().unwrap() {
        assert_eq!(row["cable_wind"].is_object(), row["bus_id"] == 2, "{row}");
    }
    let doc = f.json("1", &["wind"]);
    assert_eq!(doc["action"], "wind");
    let rot = &doc["servos"][0];
    assert_eq!(rot["bus_id"], 2);
    assert_eq!(rot["state"], "not_known");
    let text = String::from_utf8_lossy(&f.run("1", &["wind"]).stdout).to_string();
    assert!(
        text.contains("stand jog --id 2 -1") && !text.contains("by hand"),
        "{text}"
    );
    // Either servo's bus ID names the stand.
    let doc = f.json("1", &["wind", "--id", "1"]);
    assert_eq!(doc["servos"][0]["bus_id"], 2);
    let doc = f.json("1", &["wind", "--at-6-down", "--id", "1"]);
    assert_eq!(doc["confirmed"], "at_6_down");
    assert_eq!(doc["servos"][0]["state"], "known");
    assert_eq!(doc["servos"][0]["angle_deg"], 0.0);
    f.json("1", &["move", "9H"]);
    assert_eq!(
        f.run("1", &["wind", "--at-6-down", "--confirm", "0"])
            .status
            .code(),
        Some(2)
    );
}

/// Norm 204 on #3143 (Walter 214's hold): a cable wind the person
/// confirms with `stand wind --confirm` carries to the next command, so a
/// stand away from 6 down can be moved by one command after another. Each
/// command's simulated stand reads count 2048, set here to read 120°,
/// where another turn is within the stand's reach (Norm 192's case 3).
#[test]
fn a_confirm_carries_to_the_next_command() {
    let f = Fixture::new("carry").with_stand();
    let path = f.0.join("stands.json");
    let mut store: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    // 120° is 1365 counts: count 2048 reads 120° with the zero at 683.
    store["stands"][0]["rotation"]["zero"] = json!(683);
    store["stands"][0]["rotation"]["wind_counts"] = json!(1365);
    std::fs::write(&path, serde_json::to_vec_pretty(&store).unwrap()).unwrap();
    let doc = f.json("1", &["wind"]);
    assert_eq!(doc["servos"][0]["state"], "to_confirm");
    let doc = f.json("1", &["wind", "--confirm", "120"]);
    assert_eq!(doc["servos"][0]["state"], "known");
    let doc = f.json("1", &["wind"]);
    assert_eq!(doc["servos"][0]["state"], "known", "carried, nothing asked");
    f.json("1", &["move", "--rotation", "110"]);
    let kept: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let r = &kept["stands"][0]["rotation"];
    assert_eq!(r["wind"], "kept");
    let deg = |v: &Value| v.as_f64().unwrap() * 360.0 / 4096.0;
    let near = |d: f64, want: f64| assert!((d - want).abs() < 0.5, "{d} {r}");
    match r["moving"].as_array() {
        // Followed to the end: kept at 110°, and its release to carry.
        None => {
            near(deg(&r["wind_counts"]), 110.0);
            assert!(r["released_raw"].is_u64(), "{r}");
        }
        // Following lapsed on the way (a process held up past the gap,
        // #3174): the move stays kept under way, 120° to 110°, never a
        // settled 120°, and the next command asks for it at 110°.
        Some(way) => {
            near(deg(&way[0]), 120.0);
            near(deg(&way[1]), 110.0);
            assert!(r["released_raw"].is_null(), "{r}");
            let doc = f.json("1", &["wind"]);
            assert_eq!(doc["servos"][0]["state"], "to_confirm");
            near(doc["servos"][0]["angle_deg"].as_f64().unwrap(), 110.0);
        }
    }
}

/// Vernon 295 on #3143: with two stands matched on one controller, a
/// confirm must say which with --id; without it, nothing is kept.
#[test]
fn with_two_stands_a_confirm_says_which() {
    let f = Fixture::new("two-stands").stand_with(2048, None, Some(0));
    let path = f.0.join("stands.json");
    let mut store: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut other = store["stands"][0].clone();
    other["rotation"]["bus_id"] = json!(4);
    other["tilt"]["bus_id"] = json!(3);
    store["stands"].as_array_mut().unwrap().push(other);
    std::fs::write(&path, serde_json::to_vec_pretty(&store).unwrap()).unwrap();
    let out = f.run("1", &["wind", "--at-6-down"]);
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(
        e.contains("several stands are matched: say which with --id"),
        "{e}"
    );
    let after: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for st in after["stands"].as_array().unwrap() {
        assert!(st["rotation"]["wind"].is_null(), "nothing kept: {st}");
    }
}
