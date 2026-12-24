//! `timegrapher-mcp`: the timegrapher as an MCP server over stdio, for chat
//! apps that cannot run a command line (docs/reference/mcp.md). Every tool runs the
//! `timegrapher` program with `--json` and returns its document unchanged,
//! so this server and the command line give the same answers.

mod caveats;
mod cli;
#[cfg(test)]
mod corpus_tests;
mod guidance;
mod lifecycle;
mod live;
mod progress;
mod summary;
mod takes;
mod tools;
mod views;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, GetPromptRequestParams,
    GetPromptResponse, GetPromptResult, InitializeResult, ListPromptsResult, ListResourcesResult,
    ListToolsResult, PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse,
    ReadResourceResult,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};

struct Server {
    policy: cli::Policy,
    closed: tokio::sync::watch::Receiver<bool>,
}

/// The MCP types are built from their wire form, which is what the spec
/// documents and what a reader of this file can check against it.
fn wire<T: DeserializeOwned>(v: Value) -> Result<T, ErrorData> {
    serde_json::from_value(v).map_err(|e| ErrorData::internal_error(e.to_string(), None))
}

/// A result, built from its wire form, marked complete. The 2026-07-28
/// revision of MCP requires `resultType` on every result and rmcp leaves it
/// out of a result built from JSON without it; rmcp takes it off again for
/// chat apps on older revisions.
fn complete<T: DeserializeOwned>(mut v: Value) -> Result<T, ErrorData> {
    v["resultType"] = json!("complete");
    wire(v)
}

fn info() -> Value {
    json!({
        "protocolVersion": rmcp::model::ProtocolVersion::default(),
        "capabilities": { "tools": {}, "resources": {}, "prompts": {} },
        "serverInfo": {
            "name": "timegrapher",
            "title": "Open Timegrapher",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": guidance::INSTRUCTIONS,
    })
}

/// A failed call the agent can read and act on (MCP's `isError` result,
/// rather than a protocol error the chat app would hide).
fn tool_error(text: String) -> CallToolResult {
    complete(json!({ "content": [{ "type": "text", "text": text }], "isError": true }))
        .expect("a text result")
}

async fn call(
    name: &str,
    args: &Map<String, Value>,
    context: &RequestContext<RoleServer>,
    policy: &cli::Policy,
    closed: tokio::sync::watch::Receiver<bool>,
) -> Result<CallToolResult, ErrorData> {
    let Some(tool) = tools::find(name) else {
        return Err(ErrorData::invalid_params(
            format!("no tool named {name}"),
            None,
        ));
    };
    let mut line = match tools::command_line(tool, args) {
        Ok(line) => line,
        Err(e) => return Ok(tool_error(e)),
    };
    let destination = if tool.name == "record_position" {
        match takes::destination(args) {
            Ok(path) => Some(path),
            Err(error) => return Ok(tool_error(error)),
        }
    } else {
        None
    };
    let deadline = match policy.budget(name, args).and_then(cli::deadline) {
        Ok(deadline) => deadline,
        Err(e) => return Ok(tool_error(e)),
    };
    let scope = cli::Scope {
        context,
        closed,
        deadline,
    };
    // A recording the chat app retries with the same take_id is answered
    // from the take already made; two calls never share the microphone.
    let take = destination
        .as_ref()
        .and_then(|target| takes::key(args, target));
    if let Some(r) = take.as_ref().and_then(takes::recorded) {
        return complete(r);
    }
    let _mic = if tools::listens(tool) {
        match takes::claim_mic() {
            Some(mic) => Some(mic),
            None => return Ok(tool_error(takes::BUSY.into())),
        }
    } else {
        None
    };
    // Another call may have completed between the first lookup and claiming
    // the microphone. Recheck without introducing any asynchronous gap.
    if let Some(r) = take.as_ref().and_then(takes::recorded) {
        return complete(r);
    }
    // The Recording view's readings over time come from the same run.
    let recording_view = tool.name == "analyze_recording";
    let (extras, _windows) = views::analyze_extras();
    if recording_view {
        line.splice(1..1, extras.iter().cloned());
    }
    // Tests read a file in place of the microphone, which CI does not have.
    if tool.name == "record_position" {
        if let Some(f) = std::env::var_os("TIMEGRAPHER_MCP_TEST_INPUT") {
            line.insert(1, format!("--file={}", f.to_string_lossy()));
        }
    }
    // While it records, the command keeps its latest readings in a file
    // for the Live view and the progress messages, when the chat app can
    // show either; the file goes when the call ends.
    let feed = (tool.name == "record_position" && live::wanted(context)).then(live::Feed::start);
    if let Some(f) = &feed {
        line.insert(1, format!("--live={}", f.path().display()));
    }
    // A recording takes as long as it records: say how far it has got, and
    // stop it (the child goes with the future) when the chat app cancels.
    let progress = (tool.name == "record_position")
        .then(|| progress::report(context, args, feed.as_ref().map(|f| f.path().to_path_buf())))
        .flatten();
    let out = run_line(&scope, &line, destination).await;
    drop(progress);
    let out = match out {
        Ok(out) => out,
        Err(e) => return Ok(tool_error(e.to_string())),
    };
    // JSON may describe a partial result or diagnostics from a failed
    // command. Its presence never turns an unsuccessful exit into success.
    if out.exit_code != Some(0) || out.json.is_none() {
        return complete(failed(&line[0], out));
    }
    let doc = out
        .json
        .expect("successful command with JSON checked above");
    // What only the charts draw stays out of what the model reads.
    let mut doc = doc;
    let series_charts =
        (tool.name == "check_steadiness").then(|| views::take_series_charts(&mut doc));
    let profile_charts = compact(tool, args, &mut doc);
    let mut result = json!({
        "content": text_blocks(&doc, tool, &out.stderr),
        "structuredContent": doc,
    });
    if recording_view {
        let recording = line.last().cloned().unwrap_or_default();
        if let Err(e) =
            recording_charts(&mut result, &doc, &extras, &recording, &scope, policy).await
        {
            return Ok(tool_error(e.to_string()));
        }
    }
    if let Some(charts) = series_charts.or(profile_charts) {
        result["_meta"] = json!({ views::META_KEY: charts });
    }
    view_meta(&doc, &mut result);
    if let Some(k) = take {
        takes::remember(k, &result);
    }
    complete(result)
}

/// The compact documents of the tools whose CLI document runs to hundreds
/// of kB (#2097): `beat_shape` without its windows unless asked for,
/// `tick_tock_profile` with its curves for the view unless asked for
/// (returned, for the result's `_meta`), and `list_calibres`' rows for a list.
fn compact(tool: &tools::ToolSpec, args: &Map<String, Value>, doc: &mut Value) -> Option<Value> {
    match tool.name {
        "beat_shape" if args.get(tools::WINDOWS) != Some(&Value::Bool(true)) => {
            views::shape_compact(doc);
        }
        "list_calibres" => views::calibres_compact(doc),
        "tick_tock_profile" if args.get(tools::CURVES) != Some(&Value::Bool(true)) => {
            return views::profile_charts(doc);
        }
        _ => {}
    }
    None
}

/// Run the command `line`, writing a recording to `destination`'s folder,
/// when it names one, as the operating system spells it.
async fn run_line(
    scope: &cli::Scope<'_>,
    line: &[String],
    destination: Option<takes::Target>,
) -> Result<cli::Outcome, cli::RunError> {
    if let Some(takes::Target::Folder(folder)) = destination {
        let mut native: Vec<std::ffi::OsString> =
            line.iter().map(std::ffi::OsString::from).collect();
        // record_position has at most one positional argument, its folder,
        // and a folder makes it last.
        *native.last_mut().expect("record folder argument") = folder.into_os_string();
        scope.run(&native, None).await
    } else {
        scope.run(line, None).await
    }
}

/// The Recording view's charts, from the same run, in the result's
/// `_meta`, and any warning the charts gave beside the text.
async fn recording_charts(
    result: &mut Value,
    doc: &Value,
    extras: &[String],
    recording: &str,
    scope: &cli::Scope<'_>,
    policy: &cli::Policy,
) -> Result<(), cli::RunError> {
    let (charts, warning) =
        views::analyze_charts(doc, extras, recording, scope, policy.profile).await?;
    result["_meta"] = json!({ views::META_KEY: charts });
    if let Some(warning) = warning {
        result["content"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "type": "text", "text": warning }));
    }
    Ok(())
}

/// A command that failed: what it said, and any JSON it left, which never
/// turns its failure into success.
fn failed(command: &str, out: cli::Outcome) -> Value {
    let code = out
        .exit_code
        .map_or("no exit code".to_string(), |c| format!("exit code {c}"));
    // The tool's error gives the command line's own error lines; the rest
    // of its stderr goes to this server's log, as it went nowhere else
    // (#2103).
    let said = if out.stderr.is_empty() {
        "nothing".to_string()
    } else {
        if cli::said(&out.stderr) != out.stderr {
            eprintln!(
                "timegrapher-mcp: timegrapher {command} said:\n{}",
                out.stderr
            );
        }
        cli::failure_text(&out.stderr)
    };
    let mut result = json!({
        "content": [{ "type": "text", "text": format!(
            "timegrapher {command} failed ({code}): {said}"
        ) }],
        "isError": true,
    });
    if let Some(doc) = out.json {
        result["content"].as_array_mut().unwrap().push(json!({
            "type": "text",
            "text": serde_json::to_string(&doc).unwrap_or_default(),
        }));
        result["structuredContent"] = doc;
    }
    result
}

/// The text blocks carry, first, a lead in plain words (the readings
/// with their standard errors, what limits them, notes), so a model reads
/// that before the numbers; then the same document as the structured
/// content, for chat apps that show the model only text, with any
/// warnings from stderr after it.
fn text_blocks(doc: &Value, tool: &tools::ToolSpec, stderr: &str) -> Vec<Value> {
    let mut lead: Vec<String> = summary::lead(doc).into_iter().collect();
    lead.extend(tools::notes(tool).into_iter().map(|n| format!("Note: {n}")));
    let mut text = serde_json::to_string(doc).unwrap_or_default();
    if !stderr.is_empty() {
        text.push_str("\n\nThe command also said:\n");
        text.push_str(stderr);
    }
    let mut content = Vec::new();
    if !lead.is_empty() {
        content.push(json!({ "type": "text", "text": lead.join("\n\n") }));
    }
    content.push(json!({ "type": "text", "text": text }));
    content
}

/// What the views say in core's words, put in the result's `_meta` beside
/// the charts: what limits the readings (in the same words as the notes),
/// a `profile` result's facts, the ± beside each figure, the sentence
/// for no regular beat, why no beats are counted yet, and each series' own
/// caveats.
fn view_meta(doc: &Value, result: &mut Value) {
    let profile = doc["schema"]
        .as_str()
        .is_some_and(|s| s.starts_with("timegrapher.profile/"));
    let limits = caveats::limits(doc);
    let entries = [
        (
            caveats::META_KEY,
            (!limits.is_empty()).then(|| json!(limits)),
        ),
        (
            views::PROFILE_FACTS_KEY,
            profile.then(|| views::profile_facts(doc)).flatten(),
        ),
        (views::PM_KEY, views::pm_texts(doc)),
        (caveats::NO_BEAT_KEY, caveats::no_beat(doc).map(Value::from)),
        (
            caveats::NOT_COUNTED_KEY,
            caveats::beats_not_counted(doc).map(Value::from),
        ),
        (caveats::SERIES_KEY, caveats::series_limits(doc)),
        (views::RESERVE_KEY, views::reserve_view(doc)),
    ];
    for (key, value) in entries {
        if let Some(value) = value {
            if !result["_meta"].is_object() {
                result["_meta"] = json!({});
            }
            result["_meta"][key] = value;
        }
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> InitializeResult {
        wire(info()).expect("server info")
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let list: Vec<Value> = tools::TOOLS
            .iter()
            .map(tools::definition)
            .chain([guidance::guide_definition(), live::definition()])
            .collect();
        complete(json!({ "tools": list }))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = request.arguments.unwrap_or_default();
        if request.name == guidance::GUIDE_TOOL {
            let page = args.get("page").and_then(Value::as_str);
            return Ok(complete::<CallToolResult>(guidance::guide(page))?.into());
        }
        if request.name == live::TOOL {
            return Ok(complete::<CallToolResult>(live::status())?.into());
        }
        Ok(call(
            &request.name,
            &args,
            &context,
            &self.policy,
            self.closed.clone(),
        )
        .await?
        .into())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let list: Vec<Value> = guidance::DOCS
            .iter()
            .map(|d| {
                json!({
                    "uri": d.uri,
                    "name": d.name,
                    "title": d.title,
                    "description": d.description,
                    "mimeType": "text/markdown",
                    "size": d.text.len(),
                })
            })
            .chain(std::iter::once(views::resource()))
            .collect();
        complete(json!({ "resources": list }))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        if request.uri == views::URI {
            let result: ReadResourceResult = complete(json!({ "contents": [views::contents()] }))?;
            return Ok(result.into());
        }
        let Some(d) = guidance::find(&request.uri) else {
            return Err(ErrorData::resource_not_found(
                format!("no resource {}", request.uri),
                None,
            ));
        };
        let result: ReadResourceResult = complete(json!({
            "contents": [{ "uri": d.uri, "mimeType": "text/markdown", "text": d.text }],
        }))?;
        Ok(result.into())
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        complete(json!({ "prompts": [{
            "name": guidance::PROMPT_NAME,
            "title": guidance::PROMPT_TITLE,
            "description": guidance::PROMPT_DESCRIPTION,
            "arguments": [{
                "name": "watch",
                "description": "The watch or its calibre, if you know it.",
                "required": false,
            }],
        }]}))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        if request.name != guidance::PROMPT_NAME {
            return Err(ErrorData::invalid_params(
                format!("no prompt named {}", request.name),
                None,
            ));
        }
        let watch = request
            .arguments
            .as_ref()
            .and_then(|a| a.get("watch"))
            .and_then(|w| w.as_str());
        let result: GetPromptResult = complete(json!({
            "description": guidance::PROMPT_DESCRIPTION,
            "messages": [{
                "role": "user",
                "content": { "type": "text", "text": guidance::prompt_text(watch) },
            }],
        }))?;
        Ok(result.into())
    }
}

/// What `--help` prints: this program is started by a chat app, not run
/// by hand, so it says so and where the set-up is, rather than waiting on
/// stdin for an `initialize` that never comes (#2186). The settings are
/// the ones `cli::program` and `cli::Policy` read.
fn help() -> String {
    let mut text = String::from(
        "\
timegrapher-mcp: the timegrapher as an MCP server over stdio.

A chat app (Claude Desktop, an editor) starts this program and talks to it
on stdin and stdout; it is not run by hand. See docs/reference/mcp.md for
the set-up.

Usage:
  timegrapher-mcp             serve MCP on stdin and stdout
  timegrapher-mcp --help      print this help
  timegrapher-mcp --version   print the version

Environment:
  TIMEGRAPHER_CLI
      the timegrapher program's full path (default: beside this program,
      else on PATH)
",
    );
    for (name, default, what) in cli::limits() {
        text.push_str(&format!(
            "  {name}\n      {what}, seconds (default {default})\n"
        ));
    }
    text
}

/// What a first argument asks to be printed instead of serving, if any.
fn printed_for(arg: Option<&str>) -> Option<String> {
    match arg? {
        "--version" | "-V" => Some(format!("timegrapher-mcp {}\n", env!("CARGO_PKG_VERSION"))),
        "--help" | "-h" => Some(help()),
        _ => None,
    }
}

fn main() -> std::process::ExitCode {
    if let Some(text) = printed_for(std::env::args().nth(1).as_deref()) {
        print!("{text}");
        return std::process::ExitCode::SUCCESS;
    }
    let policy = match cli::Policy::load() {
        Ok(policy) => policy,
        Err(e) => {
            eprintln!("timegrapher-mcp: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let served = runtime.block_on(async {
        let (closed, receiver) = tokio::sync::watch::channel(false);
        let (input, output) = rmcp::transport::stdio();
        let transport = (
            lifecycle::Transport::new(input, closed.clone()),
            lifecycle::Transport::new(output, closed),
        );
        let service = Server {
            policy,
            closed: receiver,
        }
        .serve(transport)
        .await?;
        service.waiting().await?;
        Ok::<_, Box<dyn std::error::Error>>(())
    });
    match served {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            // stdout is the protocol; anything for people goes to stderr.
            eprintln!("timegrapher-mcp: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod help_tests {
    use super::*;

    /// `--help` prints help rather than serving, and names every setting
    /// `cli::Policy` and `cli::program` read (#2186).
    #[test]
    fn help_and_version_print_instead_of_serving() {
        for arg in ["--help", "-h"] {
            let text = printed_for(Some(arg)).expect(arg);
            assert!(text.starts_with("timegrapher-mcp: "), "{text}");
            for name in [
                "TIMEGRAPHER_CLI",
                "TIMEGRAPHER_MCP_PROCESSING_TIMEOUT_SECONDS",
                "TIMEGRAPHER_MCP_ACQUISITION_GRACE_SECONDS",
                "TIMEGRAPHER_MCP_PROFILE_TIMEOUT_SECONDS",
            ] {
                assert!(text.contains(name), "{name}");
            }
        }
        for arg in ["--version", "-V"] {
            let text = printed_for(Some(arg)).expect(arg);
            assert_eq!(
                text,
                format!("timegrapher-mcp {}\n", env!("CARGO_PKG_VERSION"))
            );
        }
        assert_eq!(printed_for(None), None);
        assert_eq!(printed_for(Some("--stdio")), None);
    }
}
