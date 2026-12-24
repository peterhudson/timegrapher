//! Subprocess contracts over MCP stdio, without building the CLI or
//! opening sound input.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::{json, Value};

#[allow(clippy::duplicate_mod)] // #3784 puts these files in one program.
#[path = "shared/double.rs"]
mod double;

struct Client {
    child: Child,
    messages: Receiver<String>,
    next_id: u64,
}

impl Client {
    fn start(cli: &Path, config: &Path) -> Self {
        Self::start_with_stderr(cli, config, Stdio::inherit())
    }

    /// As [`Client::start`], with the server's own stderr going to `stderr`.
    fn start_with_stderr(cli: &Path, config: &Path, stderr: Stdio) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_timegrapher-mcp"))
            .env("TIMEGRAPHER_CLI", cli)
            .env("TIMEGRAPHER_CONFIG_DIR", config)
            .env_remove("TIMEGRAPHER_MCP_TEST_INPUT")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .expect("start MCP server");
        let stdout = child.stdout.take().unwrap();
        let (sender, messages) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            messages,
            next_id: 0,
        };
        client.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "child-outcome-test", "version": "1" },
            }),
        );
        client.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        client
    }

    fn send(&mut self, message: Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let line = self
                .messages
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .expect("bounded MCP response");
            let message: Value = serde_json::from_str(&line).expect("JSON protocol response");
            if message["id"] == id {
                assert!(message.get("error").is_none(), "{message}");
                return message["result"].clone();
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn analysis_double(dir: &Path, doc: &Value) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("analyze.json"), doc.to_string()).unwrap();
    std::fs::write(
        dir.join("profile.json"),
        r#"{"schema":"timegrapher.profile/1","profile_seen":true}"#,
    )
    .unwrap();
    double::write(
        dir,
        "cli",
        r#"#!/bin/sh
folder=$(dirname "$0")
case "$1" in
analyze) cat "$folder/analyze.json" ;;
profile)
    printf '%s\n' "$@" > "$folder/profile.args"
    cat "$folder/profile.json"
    ;;
*) exit 1 ;;
esac
"#,
        r#"@echo off
if "%~1"=="analyze" goto analyze
if not "%~1"=="profile" exit 1
:arg
>>"%~dp0profile.args" echo %~1
shift /1
if not "%~1"=="" goto arg
type "%~dp0profile.json"
exit 0
:analyze
type "%~dp0analyze.json"
exit 0
"#,
    )
}

#[test]
fn analyze_result_and_lead_keep_the_clis_authoritative_clock() {
    let dir = Scratch(std::env::temp_dir().join(format!(
        "timegrapher-mcp-clock-contract-{}",
        std::process::id()
    )));
    let cases: Value = serde_json::from_str(include_str!("fixtures/analysis_rates.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let mut doc = case["doc"].clone();
        doc["duration_s"] = json!(60);
        doc["bph"] = json!(21600);
        doc["input"] = json!({ "settings": { "lift_deg": 52 } });
        let cli = analysis_double(&dir.0.join(name), &doc);
        let mut client = Client::start(&cli, &dir.0.join("config"));
        let result = client.request(
            "tools/call",
            json!({ "name": "analyze_recording", "arguments": {
                "recording": dir.0.join("unused.wav").to_string_lossy() } }),
        );
        assert_ne!(result["isError"], true, "{name}: {result}");
        assert_eq!(
            result["structuredContent"], doc,
            "{name}: raw/USB data changed"
        );
        let lead = result["content"][0]["text"].as_str().unwrap();
        assert!(
            lead.starts_with(case["expected_lead"].as_str().unwrap()),
            "{name}: {lead}"
        );
        assert!(
            lead.contains(case["expected_basis"].as_str().unwrap()),
            "{name}: {lead}"
        );
    }
}

#[test]
fn auxiliary_profile_uses_effective_analysis_settings() {
    let dir = Scratch(std::env::temp_dir().join(format!(
        "timegrapher-mcp-profile-contract-{}",
        std::process::id()
    )));
    for (name, args, lift, bph) in [
        ("calibre", json!({ "calibre": "ETA 6497-2" }), 44, 21600),
        (
            "override",
            json!({ "calibre": "ETA 6497-2", "lift_deg": 50, "bph": 18000 }),
            50,
            18000,
        ),
        ("default", json!({}), 52, 28800),
        ("top-level-lift", json!({}), 53, 21600),
    ] {
        let mut doc = json!({
            "schema": "timegrapher.analyze/2", "watch_heard": true,
            "duration_s": 60, "bph": bph, "lift_deg": lift,
            "overall": { "rate_s_per_day": 6 },
            "input": { "settings": { "lift_deg": lift } },
        });
        if name == "top-level-lift" {
            doc["input"]["settings"]
                .as_object_mut()
                .unwrap()
                .remove("lift_deg");
        }
        let cli = analysis_double(&dir.0.join(name), &doc);
        let mut client = Client::start(&cli, &dir.0.join("config"));
        let mut args = args;
        args["recording"] = json!(dir.0.join("unused.wav").to_string_lossy());
        let result = client.request(
            "tools/call",
            json!({ "name": "analyze_recording", "arguments": args }),
        );
        assert_ne!(result["isError"], true, "{name}: {result}");
        assert_eq!(result["structuredContent"], doc);
        assert_eq!(
            result["_meta"]["timegrapher/charts"]["profile"]["profile_seen"],
            true
        );
        let child_args = std::fs::read_to_string(dir.0.join(name).join("profile.args")).unwrap();
        let child_args: Vec<_> = child_args.lines().collect();
        assert!(
            child_args.contains(&format!("--lift={lift}").as_str()),
            "{name}: {child_args:?}"
        );
        assert!(
            child_args.contains(&format!("--bph={bph}").as_str()),
            "{name}: {child_args:?}"
        );
        // Core's beat-shape stretch: settled after 20 s, then the 40 s left
        // of this 60 s recording.
        assert!(
            child_args.contains(&"--at=20"),
            "profile reads core's beat-shape stretch: {child_args:?}"
        );
        assert!(child_args.contains(&"--span=40"), "{child_args:?}");
    }
}

#[test]
fn no_regular_beat_reaches_the_view_in_cores_words() {
    let dir = Scratch(
        std::env::temp_dir().join(format!("timegrapher-mcp-no-beat-{}", std::process::id())),
    );
    for (name, bph_set, scatter) in [
        ("auto", None, "8.6 ms"),
        ("supplied", Some(28800), "8.6 ms, 6.9% of a beat"),
    ] {
        let mut doc = json!({
            "schema": "timegrapher.analyze/2", "watch_heard": false,
            "duration_s": 60, "bph": 28800, "lift_deg": 52, "jitter_us": 8600.0,
        });
        if let Some(bph) = bph_set {
            doc["bph_set"] = json!(bph);
        }
        let cli = analysis_double(&dir.0.join(name), &doc);
        let mut client = Client::start(&cli, &dir.0.join("config"));
        let result = client.request(
            "tools/call",
            json!({ "name": "analyze_recording",
                "arguments": { "recording": dir.0.join("unused.wav").to_string_lossy() } }),
        );
        assert_ne!(result["isError"], true, "{result}");
        assert_eq!(
            result["_meta"]["timegrapher/no_beat"],
            format!(
                "No regular beat found (timing scatter {scatter}). There are no rate, \
                     amplitude or beat error readings."
            )
        );
    }
}

/// The Beats tile's words reach the view while no beats are counted yet,
/// and only then (#3011).
#[test]
fn beats_not_counted_yet_reach_the_view_in_cores_words() {
    let dir = Scratch(std::env::temp_dir().join(format!(
        "timegrapher-mcp-not-counted-{}",
        std::process::id()
    )));
    for (name, duration_s, words) in [
        ("waiting", 8, json!("beats not counted under 10 s of sound")),
        ("counted", 12, json!(null)),
    ] {
        let doc = json!({
            "schema": "timegrapher.analyze/3", "watch_heard": true,
            "duration_s": duration_s, "bph": 28800, "lift_deg": 52,
        });
        let cli = analysis_double(&dir.0.join(name), &doc);
        let mut client = Client::start(&cli, &dir.0.join("config"));
        let result = client.request(
            "tools/call",
            json!({ "name": "analyze_recording",
                "arguments": { "recording": dir.0.join("unused.wav").to_string_lossy() } }),
        );
        assert_ne!(result["isError"], true, "{result}");
        assert_eq!(
            result["_meta"]["timegrapher/beats_not_counted"], words,
            "{name}"
        );
    }
}

#[test]
fn invalid_capture_seconds_never_spawn_a_child() {
    let dir = Scratch(std::env::temp_dir().join(format!(
        "timegrapher-mcp-duration-contract-{}",
        std::process::id()
    )));
    std::fs::create_dir_all(&dir.0).unwrap();
    let cli = double::write(
        &dir.0,
        "cli",
        r#"#!/bin/sh
folder=$(dirname "$0")
printf '%s\n' "$@" > "$folder/started"
printf '%s\n' '{"schema":"timegrapher.test/1"}'
"#,
        r#"@echo off
:arg
>>"%~dp0started" echo %~1
shift /1
if not "%~1"=="" goto arg
echo {"schema":"timegrapher.test/1"}
exit 0
"#,
    );
    let mut client = Client::start(&cli, &dir.0.join("config"));
    for tool in ["record_position", "check_microphone"] {
        for seconds in [
            json!(0),
            json!(-1),
            json!(1e300),
            json!(1e-300),
            json!("NaN"),
        ] {
            let mut args = json!({ "seconds": seconds });
            if tool == "record_position" {
                args["folder"] = json!(dir.0.join("not-created").to_string_lossy());
                args["position"] = json!("DU");
            }
            let result = client.request("tools/call", json!({ "name": tool, "arguments": args }));
            assert_eq!(result["isError"], true, "{tool}: {result}");
            assert!(
                !dir.0.join("started").exists(),
                "invalid {tool} spawned the CLI"
            );
        }
    }
    // Omitting the acquisition length still delegates to the CLI's defaults.
    let result = client.request(
        "tools/call",
        json!({ "name": "check_microphone", "arguments": {} }),
    );
    assert_ne!(result["isError"], true, "{result}");
    let args = std::fs::read_to_string(dir.0.join("started")).unwrap();
    assert!(!args.contains("--seconds"), "{args}");
}

#[test]
fn child_exit_status_controls_success_even_with_json() {
    let dir = Scratch(std::env::temp_dir().join(format!(
        "timegrapher-mcp-child-outcome-{}",
        std::process::id()
    )));
    std::fs::create_dir_all(&dir.0).unwrap();
    let diagnostics = json!({
        "schema": "timegrapher.calibres/1",
        "calibres": [],
        "diagnostics": { "partial": true, "reason": "test fixture" },
    });
    for (case, stdout, finish, expected_code, expected_json) in [
        ("success", diagnostics.to_string(), "exit 0", "", true),
        (
            "failed-json",
            diagnostics.to_string(),
            "exit 1",
            "exit code 1",
            true,
        ),
        (
            "other-failed-json",
            diagnostics.to_string(),
            "exit 3",
            "exit code 3",
            true,
        ),
        (
            "failed-scalar-json",
            "42".into(),
            "exit 1",
            "exit code 1",
            true,
        ),
        (
            "malformed-success",
            "not JSON".into(),
            "exit 0",
            "exit code 0",
            false,
        ),
        (
            "malformed-failure",
            "not JSON".into(),
            "exit 1",
            "exit code 1",
            false,
        ),
        // Windows has no signals: a stopped process has an exit code there.
        #[cfg(unix)]
        (
            "signal-json",
            diagnostics.to_string(),
            "kill -TERM \"$$\"",
            "no exit code",
            true,
        ),
    ] {
        let (cli, invocations) = calibres_double(&dir.0, case, &stdout, finish);
        let mut client = Client::start(&cli, &dir.0.join("config"));
        let result = client.request(
            "tools/call",
            json!({ "name": "list_calibres", "arguments": {} }),
        );
        result_says_how_the_child_ended(&result, case, &stdout, expected_code, expected_json);
        if case == "failed-json" {
            failed_takes_are_not_remembered(&mut client, &dir.0, &invocations);
        }
        // An ordinary tool failure leaves the server usable for the next request.
        assert!(client.request("tools/list", json!({}))["tools"].is_array());
    }
}

/// A CLI double that logs each call to `<case>.calls`, prints `stdout`
/// and a line on stderr, and ends with `finish`: the double and its log.
fn calibres_double(dir: &Path, case: &str, stdout: &str, finish: &str) -> (PathBuf, PathBuf) {
    let invocations = dir.join(format!("{case}.calls"));
    // Fixtures contain no apostrophes; all arguments to the double are ignored.
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' call >> '{}'\nprintf '%s\\n' '{stdout}'\nprintf '%s\\n' 'child diagnostic' >&2\n{finish}\n",
        invocations.display()
    );
    std::fs::write(dir.join(format!("{case}.out")), stdout).unwrap();
    let batch = format!(
        "@echo off\n>>\"%~dp0{case}.calls\" echo call\ntype \"%~dp0{case}.out\"\n>&2 echo child diagnostic\n{finish}\n"
    );
    (double::write(dir, case, &script, &batch), invocations)
}

/// The result of `list_calibres` on the double of `case`: an error unless
/// the child exited 0 with JSON, saying how it ended, and carrying the JSON
/// it printed whenever it printed any.
fn result_says_how_the_child_ended(
    result: &Value,
    case: &str,
    stdout: &str,
    expected_code: &str,
    expected_json: bool,
) {
    let text = result["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("child diagnostic"), "{case}: {result}");
    if case == "success" {
        assert_ne!(result["isError"], true, "{result}");
    } else {
        assert_eq!(result["isError"], true, "{case}: {result}");
        assert!(text.contains(expected_code), "{case}: {result}");
        assert!(text.contains("timegrapher calibres failed"), "{result}");
    }
    if expected_json {
        assert_eq!(
            result["structuredContent"],
            serde_json::from_str::<Value>(stdout).unwrap(),
            "{case}: {result}"
        );
        assert!(text.contains(stdout), "{case}: {result}");
    } else {
        assert!(result.get("structuredContent").is_none(), "{result}");
    }
}

/// A failed take with diagnostics is never remembered as a successful
/// recording, even when retried using the same take identifier.
fn failed_takes_are_not_remembered(client: &mut Client, dir: &Path, invocations: &Path) {
    let params = json!({
        "name": "record_position",
        "arguments": { "folder": dir.to_string_lossy(), "position": "DU",
            "take_id": "failed-take" },
    });
    for _ in 0..2 {
        assert_eq!(
            client.request("tools/call", params.clone())["isError"],
            true
        );
    }
    assert_eq!(
        std::fs::read_to_string(invocations)
            .unwrap()
            .lines()
            .count(),
        3,
        "one calibre call and both failed recording attempts ran"
    );
}

#[test]
fn numeric_inputs_are_rejected_before_any_cli_child_is_spawned() {
    let dir = Scratch(std::env::temp_dir().join(format!("tg-mcp-numeric-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let cli = double::write(
        &dir.0,
        "cli",
        r#"#!/bin/sh
folder=$(dirname "$0")
printf '%s\n' "$@" > "$folder/spawned"
printf '%s\n' '{"schema":"timegrapher.analyze/2","watch_heard":false}'
"#,
        r#"@echo off
:arg
>>"%~dp0spawned" echo %~1
shift /1
if not "%~1"=="" goto arg
echo {"schema":"timegrapher.analyze/2","watch_heard":false}
exit 0
"#,
    );
    let marker = dir.0.join("spawned");
    let mut client = Client::start(&cli, &dir.0.join("config"));
    for (field, value) in [
        ("lift_deg", json!(0)),
        ("lift_deg", json!(-1)),
        ("bph", json!(u32::MAX as u64 + 1)),
        ("bph", json!(0)),
    ] {
        let mut args = json!({"recording":dir.0.join("not-read.wav").to_string_lossy()});
        args[field] = value;
        let result = client.request(
            "tools/call",
            json!({"name":"analyze_recording","arguments":args}),
        );
        assert!(
            !marker.exists(),
            "invalid {field} reached the actual CLI child: {result}"
        );
        assert_eq!(result["isError"], true, "{result}");
    }
    // Positive control proves the double is reachable and marker detection works.
    let result = client.request(
        "tools/call",
        json!({"name":"analyze_recording","arguments":{
        "recording":dir.0.join("not-read.wav").to_string_lossy(),"lift_deg":52,"bph":28800}}),
    );
    assert_ne!(result["isError"], true, "{result}");
    assert!(marker.is_file());
    let args = std::fs::read_to_string(marker).unwrap();
    assert!(args.contains("--lift=52"));
    assert!(args.contains("--bph=28800"));
}

/// A command line that fails as `doctor` did on a computer with no sound
/// card (#2103): ALSA's lines on stderr, then its own `error:` line.
fn no_sound_card_double(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    double::write(
        dir,
        "cli",
        r#"#!/bin/sh
i=0
while [ $i -lt 24 ]; do
    echo "ALSA lib confmisc.c:855:(parse_card) cannot find card '0'" >&2
    i=$((i + 1))
done
echo "error: The requested audio device is not available. It may have been disconnected." >&2
exit 1
"#,
        r#"@echo off
for /l %%i in (1,1,24) do >&2 echo ALSA lib confmisc.c:855:(parse_card) cannot find card '0'
>&2 echo error: The requested audio device is not available. It may have been disconnected.
exit 1
"#,
    )
}

/// `check_microphone` with no microphone: the tool's error is the command
/// line's own error line and the one hint naming `list_sound_inputs`,
/// without ALSA's 24 lines (#2103).
#[test]
fn a_missing_microphone_error_is_the_clis_line_and_a_hint() {
    let dir = Scratch(std::env::temp_dir().join(format!(
        "timegrapher-mcp-no-microphone-{}",
        std::process::id()
    )));
    let cli = no_sound_card_double(&dir.0);
    let mut client = Client::start(&cli, &dir.0.join("config"));
    let result = client.request(
        "tools/call",
        json!({ "name": "check_microphone", "arguments": {} }),
    );
    assert_eq!(result["isError"], true, "{result}");
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(!text.contains("ALSA"), "{text}");
    assert!(
        text.contains(
            "error: The requested audio device is not available. It may have been disconnected."
        ),
        "{text}"
    );
    assert!(text.contains("list_sound_inputs"), "{text}");
    assert_eq!(text.lines().count(), 2, "{text}");
}

/// The command line's whole stderr, ALSA's lines with it, still reaches
/// the server's own stderr, its log, when the tool's error keeps only the
/// error line (#2103).
#[test]
fn a_missing_microphones_whole_stderr_goes_to_the_servers_log() {
    let dir = Scratch(std::env::temp_dir().join(format!(
        "timegrapher-mcp-no-microphone-log-{}",
        std::process::id()
    )));
    let cli = no_sound_card_double(&dir.0);
    let mut client = Client::start_with_stderr(&cli, &dir.0.join("config"), Stdio::piped());
    let result = client.request(
        "tools/call",
        json!({ "name": "check_microphone", "arguments": {} }),
    );
    assert_eq!(result["isError"], true, "{result}");
    let mut stderr = client.child.stderr.take().unwrap();
    drop(client);
    let mut log = String::new();
    std::io::Read::read_to_string(&mut stderr, &mut log).unwrap();
    let alsa = "ALSA lib confmisc.c:855:(parse_card) cannot find card '0'";
    assert_eq!(log.lines().filter(|l| *l == alsa).count(), 24, "{log}");
    assert!(
        log.contains(
            "error: The requested audio device is not available. It may have been disconnected."
        ),
        "{log}"
    );
}
