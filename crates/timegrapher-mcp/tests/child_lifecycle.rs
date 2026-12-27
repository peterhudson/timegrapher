//! Deterministic direct-child lifecycle probes; no CLI, audio or devices.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[allow(clippy::duplicate_mod)] // #3784 puts these files in one program.
#[path = "shared/double.rs"]
mod double;

const PROCESSING: &str = "TIMEGRAPHER_MCP_PROCESSING_TIMEOUT_SECONDS";
const GRACE: &str = "TIMEGRAPHER_MCP_ACQUISITION_GRACE_SECONDS";
const PROFILE: &str = "TIMEGRAPHER_MCP_PROFILE_TIMEOUT_SECONDS";

const SH: &str = r#"#!/bin/sh
folder=$(dirname "$0")
mode=$(cat "$folder/mode")
phase=$1
if [ "$phase" = analyze ] && [ "$mode" != principal ]; then
  printf '%s\n' '{"schema":"timegrapher.analyze/2","duration_s":1,"bph":28800,"watch_heard":true,"primary_preserved":true}'
  exit 0
fi
if [ "$phase" = profile ] && [ "$mode" = nonzero ]; then
  printf '%s\n' '{"schema":"timegrapher.profile/1","failed_profile":true}'
  printf '%s\n' 'profile diagnostic' >&2
  exit 1
fi
if [ "$phase" = record ] && [ -f "$folder/record.pid" ]; then
  printf '%s\n' '{"schema":"timegrapher.test/1","retried":true}'
  exit 0
fi
if [ "$mode" = quiet ]; then
  printf '%s\n' '  10 of 60 s' '  no sound is arriving' 'ALSA lib pcm.c:1:(open) busy' >&2
fi
# Written aside and renamed, so a reader never sees the file before its PID.
printf '%s\n' "$$" > "$folder/$phase.pid.part"
mv "$folder/$phase.pid.part" "$folder/$phase.pid"
# exec keeps the blocked process the direct child whose PID was recorded.
exec sleep 30
"#;

/// The same on Windows. A batch file can't tell its process id, so the
/// blocked process holds `<phase>.pid` open for writing instead: while it
/// runs, no one else can write to that file. It blocks without starting
/// another program, and ends by itself once the fixture is deleted.
const BATCH: &str = r#"@echo off
setlocal
set "phase=%~1"
for /f "usebackq" %%m in ("%~dp0mode") do set "mode=%%m"
if "%phase%"=="analyze" if not "%mode%"=="principal" goto analyzed
if "%phase%"=="profile" if "%mode%"=="nonzero" goto failed
if "%phase%"=="record" if exist "%~dp0record.pid" goto retried
if "%mode%"=="quiet" (
  >&2 echo   10 of 60 s
  >&2 echo   no sound is arriving
  >&2 echo ALSA lib pcm.c:1:^(open^) busy
)
call :blocked >"%~dp0%phase%.pid"
exit 1
:blocked
if not exist "%~dp0mode" exit 1
goto blocked
:analyzed
echo {"schema":"timegrapher.analyze/2","duration_s":1,"bph":28800,"watch_heard":true,"primary_preserved":true}
exit 0
:failed
echo {"schema":"timegrapher.profile/1","failed_profile":true}
>&2 echo profile diagnostic
exit 1
:retried
echo {"schema":"timegrapher.test/1","retried":true}
exit 0
"#;

/// A blocked child: its process id, or on Windows the file it holds.
#[cfg(unix)]
type Running = u32;
#[cfg(windows)]
type Running = &'static std::path::Path;

struct Fixture(PathBuf);
impl Fixture {
    fn new(mode: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("tg-mcp-lifecycle-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("mode"), mode).unwrap();
        double::write(&root, "cli", SH, BATCH);
        Self(root)
    }
    #[cfg(unix)]
    fn pid(&self, phase: &str) -> Running {
        let path = self.0.join(format!("{phase}.pid"));
        wait_until(|| path.exists(), "fake child start");
        std::fs::read_to_string(path)
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }
    #[cfg(windows)]
    fn pid(&self, phase: &str) -> Running {
        let path = self.0.join(format!("{phase}.pid"));
        // Seen held, not only there: `alive` must be able to say yes.
        wait_until(|| alive(&path), "fake child start");
        Box::leak(path.into_boxed_path())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // Test assertion failures must not leave a direct fake child running.
        #[cfg(windows)]
        {
            let _ = std::fs::remove_file(self.0.join("mode"));
            let end = Instant::now() + Duration::from_secs(4);
            while std::fs::remove_dir_all(&self.0).is_err() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        #[cfg(unix)]
        if let Ok(files) = std::fs::read_dir(&self.0) {
            for file in files
                .flatten()
                .filter(|f| f.path().extension().is_some_and(|e| e == "pid"))
            {
                if let Ok(pid) = std::fs::read_to_string(file.path()) {
                    let _ = Command::new("/bin/kill")
                        .args(["-KILL", pid.trim()])
                        .stderr(Stdio::null())
                        .status();
                }
            }
        }
        #[cfg(unix)]
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[cfg(windows)]
fn alive(held: &std::path::Path) -> bool {
    // ERROR_SHARING_VIOLATION: another process has the file open.
    std::fs::OpenOptions::new()
        .write(true)
        .open(held)
        .is_err_and(|e| e.raw_os_error() == Some(32))
}
#[cfg(unix)]
fn alive(pid: Running) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}
fn wait_until(mut condition: impl FnMut() -> bool, description: &str) {
    let end = Instant::now() + Duration::from_secs(4);
    while !condition() {
        assert!(Instant::now() < end, "bounded wait: {description}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
struct Client {
    child: Child,
    messages: Receiver<String>,
    id: u64,
}
impl Client {
    fn new(fixture: &Fixture, env: &[(&str, &str)]) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_timegrapher-mcp"));
        command
            .env("TIMEGRAPHER_CLI", double::path(&fixture.0, "cli"))
            .env("TIMEGRAPHER_CONFIG_DIR", fixture.0.join("config"))
            .env_remove("TIMEGRAPHER_MCP_TEST_INPUT");
        for name in [PROCESSING, GRACE, PROFILE] {
            command.env_remove(name);
        }
        for (key, value) in env {
            command.env(key, value);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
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
            id: 0,
        };
        let id = client.begin(
            "initialize",
            json!({"protocolVersion":"2025-06-18", "capabilities":{},
            "clientInfo":{"name":"lifecycle-test","version":"1"}}),
        );
        client.result(id);
        client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        client
    }
    fn send(&mut self, message: Value) {
        let input = self.child.stdin.as_mut().unwrap();
        writeln!(input, "{message}").unwrap();
        input.flush().unwrap();
    }
    fn begin(&mut self, method: &str, params: Value) -> u64 {
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0", "id":self.id, "method":method, "params":params}));
        self.id
    }
    fn analyze(&mut self, fixture: &Fixture) -> u64 {
        self.begin("tools/call", json!({"name":"analyze_recording", "arguments":{"recording":fixture.0.join("unused.wav")}}))
    }
    fn result(&self, id: u64) -> Value {
        let end = Instant::now() + Duration::from_secs(4);
        loop {
            let line = self
                .messages
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .expect("bounded MCP response");
            let message: Value = serde_json::from_str(&line).unwrap();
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
fn text(result: &Value) -> String {
    result["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn principal_deadline_kills_and_reports_a_tool_error() {
    let fixture = Fixture::new("principal");
    let mut client = Client::new(&fixture, &[(PROCESSING, "1")]);
    let id = client.analyze(&fixture);
    let pid = fixture.pid("analyze");
    let result = client.result(id);
    assert_eq!(result["isError"], true, "{result}");
    assert!(text(&result).contains("deadline"), "{result}");
    assert!(!alive(pid), "deadline response preceded child cleanup");
}
/// A command stopped at its deadline says why as far as it had said: a
/// microphone gone silent, not only that time ran out (#4541).
#[test]
fn a_deadline_gives_the_last_line_the_command_said() {
    let fixture = Fixture::new("quiet");
    let mut client = Client::new(&fixture, &[(GRACE, "1")]);
    let folder = fixture.0.join("take");
    let id = client.begin(
        "tools/call",
        json!({"name":"record_position", "arguments":{"folder":folder, "position":"DU", "seconds":1}}),
    );
    let pid = fixture.pid("record");
    let result = client.result(id);
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(
        text(&result),
        "execution deadline exceeded; CLI child stopped. It last said: no sound is arriving"
    );
    assert!(!alive(pid));
}
#[test]
fn profile_deadlines_preserve_primary_and_never_exceed_remaining_call_budget() {
    for env in [
        [(PROCESSING, "3"), (PROFILE, "1")],
        [(PROCESSING, "1"), (PROFILE, "30")],
    ] {
        let fixture = Fixture::new("profile");
        let mut client = Client::new(&fixture, &env);
        let start = Instant::now();
        let id = client.analyze(&fixture);
        let pid = fixture.pid("profile");
        let result = client.result(id);
        assert_ne!(result["isError"], true, "{result}");
        assert_eq!(result["structuredContent"]["primary_preserved"], true);
        assert!(result["_meta"]["timegrapher/charts"]
            .get("profile")
            .is_none());
        assert!(
            text(&result).contains("Auxiliary Tick/Tock profile unavailable"),
            "{result}"
        );
        assert!(text(&result).contains("deadline"), "{result}");
        assert!(start.elapsed() < Duration::from_secs(3));
        assert!(!alive(pid));
    }
}
#[test]
fn nonzero_profile_json_is_diagnostic_and_does_not_replace_primary_success() {
    let fixture = Fixture::new("nonzero");
    let mut client = Client::new(&fixture, &[]);
    let id = client.analyze(&fixture);
    let result = client.result(id);
    assert_ne!(result["isError"], true, "{result}");
    assert_eq!(result["structuredContent"]["primary_preserved"], true);
    assert!(result["_meta"]["timegrapher/charts"]
        .get("profile")
        .is_none());
    assert!(text(&result).contains("profile diagnostic"), "{result}");
}
#[test]
fn cancellation_stops_principal_and_auxiliary_children() {
    for phase in ["analyze", "profile"] {
        let fixture = Fixture::new(if phase == "analyze" {
            "principal"
        } else {
            "profile"
        });
        let mut client = Client::new(&fixture, &[]);
        let id = client.analyze(&fixture);
        let pid = fixture.pid(phase);
        client.send(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id,"reason":"test cancellation"}}));
        wait_until(|| !alive(pid), "cancelled child reaped");
        // A cancelled request may have no response, but the server stays usable.
        let list = client.begin("tools/list", json!({}));
        assert!(client.result(list)["tools"].is_array());
    }
}
#[test]
fn stdin_disconnect_stops_principal_and_auxiliary_children() {
    for phase in ["analyze", "profile"] {
        let fixture = Fixture::new(if phase == "analyze" {
            "principal"
        } else {
            "profile"
        });
        let mut client = Client::new(&fixture, &[]);
        client.analyze(&fixture);
        let pid = fixture.pid(phase);
        drop(client.child.stdin.take());
        wait_until(|| !alive(pid), "disconnected child reaped");
        wait_until(
            || client.child.try_wait().unwrap().is_some(),
            "server EOF exit",
        );
    }
}
#[test]
fn acquisition_deadline_releases_mic_and_does_not_cache_failed_take() {
    let fixture = Fixture::new("principal");
    let mut client = Client::new(&fixture, &[(GRACE, "1")]);
    let params = json!({"name":"record_position", "arguments":{"folder":fixture.0.join("unused"),"position":"DU","take_id":"same-take","seconds":0.01}});
    let id = client.begin("tools/call", params.clone());
    let pid = fixture.pid("record");
    let failed = client.result(id);
    assert_eq!(failed["isError"], true, "{failed}");
    assert!(!alive(pid));
    let id = client.begin("tools/call", params);
    let retried = client.result(id);
    assert_ne!(retried["isError"], true, "{retried}");
    assert_eq!(retried["structuredContent"]["retried"], true, "{retried}");
}
#[test]
fn invalid_startup_configuration_fails_before_starting_any_cli() {
    for name in [PROCESSING, GRACE, PROFILE] {
        let fixture = Fixture::new("principal");
        let out = Command::new(env!("CARGO_BIN_EXE_timegrapher-mcp"))
            .env(name, "NaN")
            .env("TIMEGRAPHER_CLI", double::path(&fixture.0, "cli"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains(name));
        assert!(!fixture.0.join("analyze.pid").exists());
    }
}
