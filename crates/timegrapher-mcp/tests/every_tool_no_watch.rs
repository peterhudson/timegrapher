//! One input, every reader (#2429, fixture 1), through the MCP tools: two
//! minutes of a stand's noise with no watch, read by `analyze_recording`,
//! `run_session`, `long_run` and `check_steadiness`. Each gives the one
//! answer: no watch heard, no rate, amplitude or beat error, no beat rate
//! where none was set, and in words the sentence that says so, with the
//! same reason. The CLI's own readers are checked on the same input in
//! `crates/timegrapher-cli/tests/every_reader_no_watch.rs`.
//!
//! A tool that still gives another answer is listed in [`KNOWN`] with its
//! issue, and the test requires it still to differ: the list only shrinks.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// The tools that do not yet give the fixture's answer, each with the
/// issue that fixes it.
const KNOWN: &[(&str, u32)] = &[
    ("long_run: bph", 2738),
    ("long_run: reason in words", 2738),
    ("check_steadiness: bph", 2738),
    ("check_steadiness: reason in words", 2738),
];

/// The `timegrapher` program, as the stdio suite finds it: TIMEGRAPHER_CLI,
/// else TIMEGRAPHER_MCP_TEST_CLI (CI's test job, #804), else built into a
/// target folder of its own without sound input.
fn cli() -> PathBuf {
    if let Some(path) =
        std::env::var_os("TIMEGRAPHER_CLI").or_else(|| std::env::var_os("TIMEGRAPHER_MCP_TEST_CLI"))
    {
        return path.into();
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let target = root.join("target/mcp-test-cli");
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "--locked",
            "--quiet",
            "-p",
            "timegrapher-cli",
            "--no-default-features",
            "--release",
        ])
        .env("CARGO_TARGET_DIR", &target)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success());
    target
        .join("release")
        .join(format!("timegrapher{}", std::env::consts::EXE_SUFFIX))
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Client {
    child: Child,
    out: BufReader<std::process::ChildStdout>,
    id: u64,
}

impl Client {
    fn start(cli: &Path, input: &Path, config: &Path) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_timegrapher-mcp"))
            .env("TIMEGRAPHER_CLI", cli)
            .env("TIMEGRAPHER_MCP_TEST_INPUT", input)
            .env("TIMEGRAPHER_CONFIG_DIR", config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start timegrapher-mcp");
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut c = Client { child, out, id: 0 };
        c.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "every-tool-no-watch", "version": "1" },
            }),
        );
        c.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        c
    }

    fn send(&mut self, msg: Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let id = self.id;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let mut line = String::new();
            assert!(self.out.read_line(&mut line).unwrap() > 0, "server closed");
            let msg: Value = serde_json::from_str(&line).expect("one JSON message per line");
            if msg["id"] == id {
                assert!(msg.get("error").is_none(), "{method}: {msg}");
                return msg["result"].clone();
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let r = self.request(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        );
        assert!(r.get("isError").is_none(), "{tool}: {r}");
        r
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The `no_watch` caveat's reason in `doc`'s caveats, if it has one.
fn no_watch(doc: &Value) -> Option<&str> {
    (doc["caveats"].as_array()?.iter())
        .find(|c| c["code"] == "no_watch")
        .and_then(|c| c["reason"].as_str())
}

/// The text a tool gives the model, all its parts.
fn said(r: &Value) -> String {
    (r["content"].as_array().unwrap().iter())
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The sentence every tool gives where no watch is heard, with its reason:
/// the stand's noise is no watch by its timing scatter.
fn says_no_watch_by_scatter(text: &str) -> bool {
    text.contains("No regular beat found (timing scatter")
        && text.contains("There are no rate, amplitude or beat error readings.")
}

/// What each tool gave, as (what, agrees with the fixture's answer).
struct Checks(Vec<(String, bool)>);
impl Checks {
    fn check(&mut self, what: &str, agrees: bool) {
        self.0.push((what.to_string(), agrees));
    }
    fn null(&mut self, what: &str, v: &Value) {
        self.check(what, v.is_null());
    }
}

#[test]
fn stand_noise_is_no_watch_in_every_tool() {
    let cli = cli();
    let dir =
        Dir(std::env::temp_dir().join(format!("otg-every-tool-no-watch-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    let take = dir.0.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let wav = take.join("DU.wav");
    let audio = timegrapher_core::audio::Audio {
        samples: timegrapher_core::edge_takes::silence(120.0, 1),
        sample_rate: 48_000,
    };
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let mut client = Client::start(&cli, &wav, &dir.0.join("config"));
    let mut c = Checks(Vec::new());
    let file = wav.to_str().unwrap();

    let r = client.call("analyze_recording", json!({ "recording": file }));
    analyze_recording(&mut c, &r);
    let r = client.call("run_session", json!({ "paths": [take.to_str().unwrap()] }));
    run_session(&mut c, &r);
    let r = client.call("long_run", json!({ "recordings": [file] }));
    long_run(&mut c, &r);
    let r = client.call("check_steadiness", json!({ "recordings": [file] }));
    check_steadiness(&mut c, &r);
    drop(client);

    let differ: Vec<&str> = (c.0.iter())
        .filter(|(_, agrees)| !agrees)
        .map(|(what, _)| what.as_str())
        .collect();
    let unlisted: Vec<&&str> = (differ.iter())
        .filter(|d| !KNOWN.iter().any(|(k, _)| k == *d))
        .collect();
    assert!(
        unlisted.is_empty(),
        "these tools give another answer than no watch: {unlisted:?}"
    );
    let fixed: Vec<String> = (KNOWN.iter())
        .filter(|(k, _)| !differ.contains(k))
        .map(|(k, n)| format!("{k} (#{n})"))
        .collect();
    assert!(
        fixed.is_empty(),
        "these now agree: remove them from KNOWN: {fixed:?}"
    );
    for (k, _) in KNOWN {
        assert!(c.0.iter().any(|(what, _)| what == k), "no check {k:?}");
    }
}

/// `analyze_recording`: the CLI's document, the strip charts and the words.
fn analyze_recording(c: &mut Checks, r: &Value) {
    let doc = &r["structuredContent"];
    c.check(
        "analyze_recording: watch_heard",
        doc["watch_heard"] == false,
    );
    for key in ["overall", "rate_s_per_day", "amplitude_deg", "bph"] {
        c.null(&format!("analyze_recording: {key}"), &doc[key]);
    }
    c.check("analyze_recording: beats_found", doc["beats_found"] == 0);
    c.check(
        "analyze_recording: no_watch",
        no_watch(doc) == Some("scatter"),
    );
    let strip = &r["_meta"]["timegrapher/charts"]["strip"];
    for key in [
        "rate",
        "amplitude",
        "amplitude_tick",
        "amplitude_tock",
        "beat_error_drop",
        "beat_error_unlock",
    ] {
        c.check(
            &format!("analyze_recording: strip {key}"),
            strip[key].as_array().is_some_and(Vec::is_empty),
        );
    }
    c.check(
        "analyze_recording: no_beat for the view",
        r["_meta"].get("timegrapher/no_beat").is_some(),
    );
    c.check(
        "analyze_recording: reason in words",
        says_no_watch_by_scatter(&said(r)),
    );
}

/// `run_session` on the take folder.
fn run_session(c: &mut Checks, r: &Value) {
    let doc = &r["structuredContent"];
    let m = &doc["readings"][0]["measurement"];
    c.check("run_session: watch_heard", m["watch_heard"] == false);
    for key in [
        "rate_s_per_day",
        "beat_error_ms",
        "beat_error_unlock_ms",
        "amplitude_deg",
    ] {
        c.null(&format!("run_session: {key}"), &m[key]);
    }
    c.null("run_session: bph", &doc["bph"]);
    c.check("run_session: no_watch", no_watch(m) == Some("scatter"));
    c.check(
        "run_session: reason in words",
        says_no_watch_by_scatter(&said(r)),
    );
}

/// `long_run`: `long`'s document and the words.
fn long_run(c: &mut Checks, r: &Value) {
    let doc = &r["structuredContent"];
    for key in ["overall", "amplitude_deg", "rate_p05", "rate_p95"] {
        c.null(&format!("long_run: {key}"), &doc[key]);
    }
    c.null("long_run: bph", &doc["bph"]);
    c.check("long_run: no_watch", no_watch(doc) == Some("scatter"));
    c.check(
        "long_run: reason in words",
        says_no_watch_by_scatter(&said(r)),
    );
}

/// `check_steadiness`: `series`' document, the readings for the charts and
/// the words.
fn check_steadiness(c: &mut Checks, r: &Value) {
    let doc = &r["structuredContent"];
    c.null("check_steadiness: bph", &doc["bph"]);
    c.check(
        "check_steadiness: no_watch",
        no_watch(doc) == Some("scatter"),
    );
    c.check(
        "check_steadiness: findings",
        doc["findings"].as_array().is_some_and(Vec::is_empty),
    );
    let series = doc["series"].as_array().unwrap();
    c.check(
        "check_steadiness: no readings",
        series.len() == 3 && series.iter().all(|s| s["readings"] == 0),
    );
    let views = r["_meta"]["timegrapher/charts"]["views"].as_array();
    c.check(
        "check_steadiness: chart readings",
        views.is_some_and(|v| v.iter().all(|v| v["readings"]["n"] == 0)),
    );
    c.check(
        "check_steadiness: reason in words",
        says_no_watch_by_scatter(&said(r)),
    );
}
