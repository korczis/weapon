//! MCP surface over stdio (newline-delimited JSON-RPC 2.0).
//!
//! The dispatch ([`handle`], [`call_tool`]) is independent of stdio so it can be
//! unit-tested directly; [`run`] gives each call a task of its own, so that a long one holds up
//! nothing else, and writes the answers itself, one whole line at a time.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::Semaphore;
use tokio::task::{AbortHandle, JoinError, JoinSet};
use weapon_core::capability::CapabilityKind;
use weapon_core::operations::OPERATIONS;
use weapon_core::registry::unknown;
use weapon_core::remote::Effect;
use weapon_core::request::{named, only, take_token, with_token, Exec, Invoke, Request, Script};

use crate::app::AppState;

const PROTOCOL_VERSION: &str = "2024-11-05";

/// How many calls run at once. The others wait for their turn, in their order.
const MOST_CALLS: usize = 16;

/// How long a script or a joined program may go on after its client closed the input. A client that sent its calls and
/// then closed still gets the answers of the short ones.
const GRACE: Duration = Duration::from_secs(5);

/// The id of a call, as text, and the answer to it.
type Answered = (String, Option<Value>);

/// The answer of a call that ended. One that was cancelled has none.
fn answered(
    done: Result<Answered, JoinError>,
    running: &mut HashMap<String, AbortHandle>,
) -> Option<Value> {
    match done.map_err(JoinError::try_into_panic) {
        Ok((id, answer)) => {
            running.remove(&id);
            answer
        }
        Err(Ok(panic)) => std::panic::resume_unwind(panic),
        Err(Err(_)) => None,
    }
}

/// The transport-agnostic MCP loop: read newline-delimited JSON-RPC from
/// `input`, write responses to `output`. Stdio wiring lives in `main.rs`.
///
/// It ends when the input does and every call has its answer. A script and a joined program
/// get [`GRACE`] for that.
pub(crate) async fn run<R, W>(state: AppState, input: R, mut output: W) -> anyhow::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    // Lines of bytes: one that is no text is a broken message, and not the end of the session.
    let mut reader = BufReader::new(input).split(b'\n');
    // Dropped on an error of the output, they end every call.
    let mut calls = JoinSet::new();
    let mut running = HashMap::new();
    let turns = Arc::new(Semaphore::new(MOST_CALLS));
    loop {
        let answer = tokio::select! {
            Some(done) = calls.join_next() => answered(done, &mut running),
            line = reader.next_segment() => {
                let Some(line) = line? else { break };
                match message(&line) {
                    _ if line.trim_ascii().is_empty() => None,
                    Err(told) => Some(told),
                    Ok(asked) if asked["method"] == "notifications/cancelled" => {
                        let id = asked["params"]["requestId"].to_string();
                        if let Some(call) = running.remove(&id) {
                            call.abort();
                        }
                        None
                    }
                    Ok(asked) if asked["method"] == "tools/call" => {
                        let id = asked["id"].to_string();
                        let (state, turns, key) = (state.clone(), turns.clone(), id.clone());
                        let call = calls.spawn(async move {
                            let _turn = turns.acquire().await;
                            (key, handle(&state, &asked).await)
                        });
                        running.insert(id, call);
                        None
                    }
                    Ok(asked) => handle(&state, &asked).await,
                }
            }
        };
        tell(&mut output, answer).await?;
    }
    let ending = tokio::spawn(async move {
        tokio::time::sleep(GRACE).await;
        state.stop_scripts();
        // A question to a program that has ended, or that would start one, fails at once.
        let programs = state.cfg.programs.clone();
        let _ = tokio::task::spawn_blocking(move || programs.end()).await;
    });
    while let Some(done) = calls.join_next().await {
        tell(&mut output, answered(done, &mut running)).await?;
    }
    ending.abort();
    Ok(())
}

/// The message of a line, or the error that answers what is none. Without a word, whoever sent a list of
/// requests would wait for ever.
fn message(line: &[u8]) -> Result<Value, Value> {
    let asked: Value = serde_json::from_slice(line)
        .map_err(|e| err(Value::Null, -32700, &format!("parse error: {e}")))?;
    let named = asked["method"].is_string();
    let why = match named && asked["jsonrpc"] == "2.0" {
        true => return Ok(asked),
        // A notification is never answered, not even one that leaves out the version.
        false if named && asked.get("id").is_none() => return Ok(asked),
        false if !asked.is_object() => {
            "a message is one JSON object, and a list of them is not taken"
        }
        false if !named => "`method` is missing or is no text",
        false => "`jsonrpc` has to be \"2.0\"",
    };
    let id = match &asked["id"] {
        id @ (Value::String(_) | Value::Number(_)) => id.clone(),
        _ => Value::Null,
    };
    Err(err(id, -32600, &format!("invalid request: {why}")))
}

/// Write an answer, where there is one.
async fn tell<W: AsyncWrite + Unpin>(out: &mut W, answer: Option<Value>) -> std::io::Result<()> {
    if let Some(answer) = answer {
        write_line(out, &answer).await?;
    }
    Ok(())
}

async fn write_line<W: AsyncWrite + Unpin>(out: &mut W, v: &Value) -> std::io::Result<()> {
    let s = format!("{v}\n");
    out.write_all(s.as_bytes()).await?;
    out.flush().await
}

/// Handle one JSON-RPC request. Returns `None` for notifications.
pub(crate) async fn handle(state: &AppState, req: &Value) -> Option<Value> {
    // Notifications carry no id and expect no response.
    let id = req.get("id").cloned()?;
    let method = req
        .get("method")
        .and_then(|m| m.as_str())
        .unwrap_or_default();
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    match method {
        "initialize" => Some(ok(
            id,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "weapon", "version": env!("CARGO_PKG_VERSION") }
            }),
        )),
        "ping" => Some(ok(id, json!({}))),
        "tools/list" => Some(ok(id, json!({ "tools": tool_defs() }))),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or_default();
            // A misspelt `arguments` would be a call without any.
            let names = params.as_object().into_iter().flatten();
            let names = names.map(|(name, _)| name.as_str());
            if let Err(why) = only(&["name", "arguments", "_meta"], names) {
                return Some(err(id, -32602, &why));
            }
            let given = params.get("arguments").filter(|a| !a.is_null());
            let args = given.cloned().unwrap_or_else(|| json!({}));
            let (text, is_error) = call_tool(state, name, &args).await;
            Some(ok(
                id,
                json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }),
            ))
        }
        other => Some(err(id, -32601, &format!("method not found: {other}"))),
    }
}

fn ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn err(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Those of the hand-written tools that only read.
const READS: [&str; 5] = [
    "weapon_summary",
    "weapon_list",
    "weapon_describe",
    "weapon_rhai_check",
    "weapon_rhai_functions",
];

pub(crate) fn tool_defs() -> Vec<Value> {
    let kinds = CapabilityKind::WORDS.map(|(word, _)| word);
    let own = json!([
        { "name": "weapon_summary", "description": "Summary: capability counts and active modes",
          "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} } },
        { "name": "weapon_discover", "description": "Re-run discovery and return the new capability count",
          "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} } },
        { "name": "weapon_list", "description": "List capabilities, optionally filtered",
          "inputSchema": { "type": "object", "additionalProperties": false, "properties": { "query": {"type":"string"}, "kind": {"type":"string","enum":kinds}, "tag": {"type":"string"} } } },
        { "name": "weapon_describe", "description": "Describe one capability by id",
          "inputSchema": { "type": "object", "additionalProperties": false, "required": ["id"], "properties": { "id": {"type":"string"} } } },
        { "name": "weapon_invoke", "description": "Invoke a capability (orchestrate mode); a recipe takes plain words only, any other needs exec mode and its token",
          "inputSchema": with_token(Invoke::schema(), "Exec token, only for a recipe's argument that is no plain word") },
        { "name": "weapon_rhai", "description": "Run a Rhai pipeline script (orchestrate mode); answers its result and the lines it printed",
          "inputSchema": with_token(Script::schema(), "Exec token, only for sh()") },
        { "name": "weapon_rhai_check", "description": "Say whether a Rhai script parses, with the line and column of the fault, without running it",
          "inputSchema": Script::schema() },
        { "name": "weapon_rhai_functions", "description": "The functions weapon gives to a Rhai script",
          "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} } },
        { "name": "weapon_exec", "description": "Run a raw command (exec mode; requires token)",
          "inputSchema": with_token(Exec::schema(), "Exec token") }
    ]);
    let mut own = own.as_array().cloned().unwrap_or_default();
    for tool in &mut own {
        let reads = READS.iter().any(|name| tool["name"] == *name);
        tool["annotations"] = json!({ "readOnlyHint": reads, "openWorldHint": !reads });
    }
    let derived = OPERATIONS.iter().map(|o| {
        json!({
            "name": format!("weapon_{}", o.name),
            "description": o.about,
            "inputSchema": (o.input)(),
            "annotations": {
                "readOnlyHint": o.effect == Effect::Read,
                "openWorldHint": o.effect == Effect::Emit,
            },
            "_meta": { OPERATION: o.name },
        })
    });
    own.into_iter().chain(derived).collect()
}

/// Names, in a tool's `_meta`, the operation behind it. A tool that has one is also offered by the
/// page `/console` to the agent of the reader's browser (`assets/webmcp.js`): the page has a form
/// for each operation, and an agent there gets no more than the forms give.
const OPERATION: &str = "weapon/operation";

/// The tools of the page, as `tools/list` tells them.
pub(crate) fn page_tools() -> Vec<Value> {
    let all = tool_defs().into_iter();
    all.filter(|tool| tool["_meta"][OPERATION].is_string())
        .collect()
}

/// The operation a tool name stands for.
fn operation(tool: &str) -> Option<&'static str> {
    let name = tool.strip_prefix("weapon_")?;
    let mut names = OPERATIONS.iter().map(|o| o.name);
    names.find(|n| *n == name)
}

/// Returns (text payload, is_error).
pub(crate) async fn call_tool(state: &AppState, name: &str, args: &Value) -> (String, bool) {
    if let Err(why) = untyped(name).map_or(Ok(()), |schema| named(&schema, args)) {
        // A caller that may not look is told that first, and it is logged.
        let looks = ["discover", "list", "describe"];
        let looks = looks.iter().find(|word| name == format!("weapon_{word}"));
        let closed = match looks {
            Some(word) => state.may_look(word, "mcp").await.err(),
            None => None,
        };
        return (closed.unwrap_or(why), true);
    }
    match name {
        "weapon_summary" => (pretty(&state.summary().await), false),
        "weapon_discover" => match state.discover("mcp").await {
            Ok(v) => (v.to_string(), false),
            Err(e) => (e, true),
        },
        "weapon_list" if wrong_word(args).is_some() => {
            let word = wrong_word(args).unwrap_or_default();
            (format!("`{word}` is not a text"), true)
        }
        "weapon_list" => {
            let asked = |key: &str| args.get(key).and_then(Value::as_str);
            match state.list_json(asked, "mcp").await {
                Ok(v) => (pretty(&v), false),
                Err(e) => (e, true),
            }
        }
        "weapon_describe" => {
            let id = args.get("id").and_then(Value::as_str);
            // Whether the caller may look comes first, so that a refusal is logged as one.
            match state.describe_json(id.unwrap_or_default(), "mcp").await {
                Ok(Some(v)) => (pretty(&v), false),
                Ok(None) => {
                    let missing = || "`id` is missing or is not a text".into();
                    (id.map_or_else(missing, unknown), true)
                }
                Err(e) => (e, true),
            }
        }
        "weapon_invoke" => {
            let mut args = args.clone();
            let token = take_token(&mut args);
            match state.invoke(&args, &token, "mcp").await {
                Ok(v) => (pretty(&v), false),
                Err(e) => (e, true),
            }
        }
        "weapon_rhai" => {
            let mut args = args.clone();
            let token = take_token(&mut args);
            let asked = match Script::read(&args) {
                Ok(asked) => asked,
                Err(e) => return (e, true),
            };
            match state.rhai(asked.script, &token, "mcp").await {
                Ok(said) => (pretty(&json!(said)), false),
                Err(e) => (e, true),
            }
        }
        "weapon_rhai_check" => match Script::read(args) {
            Ok(asked) => (
                crate::openapi::checked(state, asked.script)
                    .await
                    .to_string(),
                false,
            ),
            Err(e) => (e, true),
        },
        "weapon_rhai_functions" => (pretty(&json!(weapon_core::rhai_engine::FUNCTIONS)), false),
        "weapon_exec" => {
            let mut args = args.clone();
            let token = take_token(&mut args);
            let asked = match Exec::read(&args) {
                Ok(asked) => asked,
                Err(e) => return (e, true),
            };
            match state.exec(asked.command, &token, "mcp").await {
                Ok(v) => (pretty(&v), false),
                Err(e) => (e, true),
            }
        }
        other => match operation(other) {
            Some(name) => match state.operate(name, args.clone(), "mcp").await {
                Ok(v) => (pretty(&v), false),
                Err(e) => (e, true),
            },
            None => (format!("unknown tool: {other}"), true),
        },
    }
}

/// The schema of a tool that reads its arguments one by one. The others have a type for all of them,
/// which refuses what it does not know.
fn untyped(name: &str) -> Option<Value> {
    const UNTYPED: [&str; 5] = [
        "weapon_summary",
        "weapon_discover",
        "weapon_list",
        "weapon_describe",
        "weapon_rhai_functions",
    ];
    let mut all = tool_defs().into_iter();
    let tool = all.find(|tool| UNTYPED.contains(&name) && tool["name"] == name);
    tool.map(|tool| tool["inputSchema"].clone())
}

/// A filter that is no text. Left out, it would give the whole list for a filtered one.
fn wrong_word(args: &Value) -> Option<&'static str> {
    let wrong = |key: &&str| {
        args.get(key)
            .is_some_and(|v| !v.is_string() && !v.is_null())
    };
    ["kind", "tag", "query"].into_iter().find(wrong)
}

fn pretty(v: &Value) -> String {
    format!("{v:#}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::TOKEN;
    use weapon_core::Config;

    /// Kept from a page, and why. A new tool stands here or is an operation.
    const NOT_IN_A_PAGE: [(&str, &str); 9] = [
        ("weapon_exec", "runs any command"),
        ("weapon_rhai", "a script may call sh() and start programs"),
        (
            "weapon_invoke",
            "starts a program, and the page has no form",
        ),
        ("weapon_discover", "changes what the server offers"),
        ("weapon_summary", "the page has no form for it"),
        ("weapon_list", "the page has no form for it"),
        ("weapon_describe", "the page has no form for it"),
        ("weapon_rhai_check", "serves the editor"),
        ("weapon_rhai_functions", "serves the editor"),
    ];

    #[test]
    fn a_page_offers_the_same_tools_but_for_the_named_ones() {
        let page = page_tools();
        for tool in tool_defs() {
            let name = tool["name"].as_str().unwrap();
            let kept = NOT_IN_A_PAGE.iter().any(|(not, _)| *not == name);
            assert_ne!(kept, page.contains(&tool), "{name}");
        }
        let behind = page.iter().map(|t| t["_meta"][OPERATION].as_str().unwrap());
        assert!(behind.eq(OPERATIONS.iter().map(|o| o.name)));
    }

    fn state() -> AppState {
        let dir = std::env::temp_dir().join(format!(
            "weapon-mcp-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        std::fs::write(dir.join("proj/justfile"), "serve:\n\techo hi\n").unwrap();
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(dir.join("scripts/say.sh"), "echo \"said $1\"\n").unwrap();
        AppState::new(Config {
            root: dir,
            ..Config::default()
        })
    }

    #[tokio::test]
    async fn initialize_returns_protocol() {
        let req = json!({"jsonrpc":"2.0","id":1,"method":"initialize"});
        let resp = handle(&state(), &req).await.unwrap();
        assert_eq!(resp["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(resp["result"]["serverInfo"]["name"], "weapon");
    }

    #[tokio::test]
    async fn notification_has_no_response() {
        let req = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        assert!(handle(&state(), &req).await.is_none());
    }

    #[tokio::test]
    async fn tools_list_has_its_own_tools_and_every_operation() {
        let req = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
        let resp = handle(&state(), &req).await.unwrap();
        let tools = resp["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 9 + OPERATIONS.len());
        let scan = tools.iter().find(|t| t["name"] == "weapon_scan").unwrap();
        assert_eq!(scan["annotations"]["readOnlyHint"], false);
        assert_eq!(scan["annotations"]["openWorldHint"], true);
        let reads = tools
            .iter()
            .filter(|t| t["annotations"]["readOnlyHint"] == true);
        let mut names: Vec<_> = reads.map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names.split_off(5),
            [
                "weapon_tools",
                "weapon_find_tools",
                "weapon_read_tools",
                "weapon_jobs",
                "weapon_records",
                "weapon_engagement",
                "weapon_events",
                "weapon_compare",
                "weapon_library",
                "weapon_correlate",
                "weapon_react",
                "weapon_audit",
                "weapon_providers",
                "weapon_manifest",
                "weapon_drift",
                "weapon_cases",
                "weapon_case",
                "weapon_evidence"
            ]
        );
        assert_eq!(names, READS);
    }

    #[tokio::test]
    async fn the_log_is_checked_over_mcp() {
        let mut cfg = (*state().cfg).clone();
        cfg.audit_log = cfg.root.join("audit.jsonl");
        let s = AppState::new(cfg);
        let args = json!({ "id": "local-say-sh", "args": ["hi"] });
        let (text, err) = call_tool(&s, "weapon_invoke", &args).await;
        assert!(!err, "{text}");
        let (text, err) = call_tool(&s, "weapon_audit", &json!({})).await;
        let told: Value = serde_json::from_str(&text).unwrap();
        let whole = (err, &told["state"], &told["lines"]);
        assert_eq!(whole, (false, &json!("whole"), &json!(2)));
    }

    #[tokio::test]
    async fn unknown_method_errors() {
        let req = json!({"jsonrpc":"2.0","id":3,"method":"nope"});
        let resp = handle(&state(), &req).await.unwrap();
        assert_eq!(resp["error"]["code"], -32601);
    }

    #[tokio::test]
    async fn call_summary_and_list() {
        let s = state();
        let (text, err) = call_tool(&s, "weapon_summary", &json!({})).await;
        assert!(!err);
        assert!(text.contains("\"capabilities\""));
        let (_t, err2) = call_tool(&s, "weapon_list", &json!({"query":"serve","tag":"just"})).await;
        assert!(!err2);
    }

    #[tokio::test]
    async fn a_list_is_filtered_by_kind_and_an_unknown_kind_is_refused() {
        let s = state();
        let (text, failed) = call_tool(&s, "weapon_list", &json!({ "kind": "script" })).await;
        let told: Value = serde_json::from_str(&text).unwrap();
        assert_eq!((told.as_array().unwrap().len(), failed), (1, false));
        assert_eq!(told[0]["name"], "say.sh");
        let (text, failed) = call_tool(&s, "weapon_list", &json!({ "kind": "scripts" })).await;
        assert!(failed && text.contains("unknown kind"), "{text}");
        let (text, failed) = call_tool(&s, "weapon_list", &json!({ "kind": ["script"] })).await;
        assert!(failed && text.contains("`kind` is not a text"), "{text}");
        let (_, failed) = call_tool(&s, "weapon_list", &json!({ "tag": null })).await;
        assert!(!failed);
    }

    /// Asked of every tool of the list, so that a new one is asked too.
    #[tokio::test]
    async fn every_tool_refuses_an_argument_it_does_not_know() {
        let s = state();
        for tool in tool_defs() {
            let name = tool["name"].as_str().unwrap();
            let (why, failed) = call_tool(&s, name, &json!({ "knd": "script" })).await;
            assert!(failed && why.contains("`knd`"), "{name}: {why}");
            assert_eq!(tool["inputSchema"]["additionalProperties"], false, "{name}");
            let (why, failed) = call_tool(&s, name, &json!([])).await;
            assert!(failed, "{name}: {why}");
        }
        let (why, _) = call_tool(&s, "weapon_list", &json!({ "knd": "script" })).await;
        assert!(why.contains("`kind`"), "{why}");
        let asked = |params: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
        let wrong = asked(json!({ "name": "weapon_list", "argument": { "kind": "script" } }));
        let told = handle(&s, &wrong).await.unwrap();
        assert_eq!(told["error"]["code"], -32602, "{told}");
        let right = asked(json!({ "name": "weapon_list", "_meta": { "progressToken": 1 } }));
        assert_eq!(
            handle(&s, &right).await.unwrap()["result"]["isError"],
            false
        );
    }

    #[tokio::test]
    async fn introspect_off_closes_the_tools_that_show_what_there_is() {
        let mut cfg = (*state().cfg).clone();
        cfg.modes.introspect = false;
        let s = AppState::new(cfg);
        for tool in ["weapon_discover", "weapon_list", "weapon_describe"] {
            for asked in [
                json!({}),
                json!({ "id": "local-say-sh" }),
                json!({ "knd": "script" }),
            ] {
                let (text, failed) = call_tool(&s, tool, &asked).await;
                assert!(failed && text.contains("introspect"), "{tool}: {text}");
            }
        }
    }

    #[tokio::test]
    async fn a_rehearsal_needs_a_scanner_whose_events_can_be_read() {
        let asked = json!({ "remote": "m", "job": "j", "script": "on(\"m.*\", |event| ());" });
        let (text, failed) = call_tool(&state(), "weapon_react", &asked).await;
        assert!(failed && text.contains('m'), "{text}");
        let more = json!({ "remote": "m", "job": "j", "script": "", "live": true });
        let (text, failed) = call_tool(&state(), "weapon_react", &more).await;
        assert!(failed && text.contains("unknown field `live`"), "{text}");
    }

    /// `just` runs a word too many as a second recipe, so weapon refuses the word.
    #[tokio::test]
    async fn an_argument_never_runs_a_second_recipe() {
        let asked = json!({ "id": "local-proj-just-serve", "args": ["serve"] });
        let (text, failed) = call_tool(&state(), "weapon_invoke", &asked).await;
        assert!(failed && text.contains("at most 0 argument(s)"), "{text}");
    }

    #[tokio::test]
    async fn exec_blocked_by_default() {
        let s = state();
        let (_t, is_err) = call_tool(&s, "weapon_exec", &json!({"command":"echo x"})).await;
        assert!(is_err, "exec must be blocked without exec mode + token");
        let (said, is_err) = call_tool(&s, "weapon_exec", &json!({})).await;
        assert!(is_err && said.contains("`command`"), "{said}");
    }

    #[tokio::test]
    async fn unknown_tool_errors() {
        let asked = json!({ "name": "l", "questions": [1] });
        let state_with = crate::app::tests::with_library();
        let told = call_tool(&state_with, "weapon_library", &asked).await;
        assert_eq!(told, ("[\n  7\n]".into(), false));
        let nobody = json!({ "remote": "nobody" });
        let (said, is_err) = call_tool(&state_with, "weapon_tools", &nobody).await;
        assert!(is_err && said.contains("nobody"), "{said}");
        for name in ["nope", "weapon_nope"] {
            let (said, is_err) = call_tool(&state(), name, &json!({})).await;
            assert!(is_err && said.contains(name), "{said}");
        }
    }

    #[tokio::test]
    async fn describe_invoke_discover_rhai_tools() {
        let s = state();
        let (_t, e) = call_tool(&s, "weapon_discover", &json!({})).await;
        assert!(!e);
        for tool in ["weapon_describe", "weapon_invoke"] {
            let told = call_tool(&s, tool, &json!({"id":"nope"})).await;
            assert_eq!(told, (unknown("nope"), true), "{tool}");
            let (said, e) = call_tool(&s, tool, &json!({})).await;
            assert!(e && said.contains("`id`"), "{tool}: {said}");
        }
        let (out, e) = call_tool(&s, "weapon_rhai", &json!({"script":"count()"})).await;
        assert!(!e);
        let said: Value = serde_json::from_str(&out).unwrap();
        assert!(said["result"].as_str().unwrap().parse::<i64>().unwrap() >= 1);
        let (_t, e) = call_tool(&s, "weapon_rhai", &json!({"script":"this is not rhai @@"})).await;
        assert!(e);
    }

    #[tokio::test]
    async fn run_loop_over_pipe() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut client, server) = tokio::io::duplex(8192);
        let (sr, sw) = tokio::io::split(server);
        let task = tokio::spawn(async move { run(state(), sr, sw).await });

        client
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n")
            .await
            .unwrap();
        client.write_all(b"\n").await.unwrap(); // blank line is skipped
        client.write_all(b"{\"method\":\"x\"}\n").await.unwrap(); // a notification
        client.write_all(b"not json\n").await.unwrap();
        client.shutdown().await.unwrap();

        let mut out = String::new();
        client.read_to_string(&mut out).await.unwrap();
        assert!(out.contains(PROTOCOL_VERSION), "got: {out}");
        assert!(out.contains("parse error"), "got: {out}");
        task.await.unwrap().unwrap();
    }

    /// Whoever sends something that is no message is told so, and the next question is still answered.
    #[tokio::test]
    async fn a_broken_message_is_answered_and_ends_nothing() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut client, server) = tokio::io::duplex(8192);
        let (sr, sw) = tokio::io::split(server);
        let task = tokio::spawn(async move { run(state(), sr, sw).await });
        let sent: [&[u8]; 6] = [
            b"[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}]\n",
            b"42\n",
            b"{\"\xff\xfe\"}\n",
            b"{\"jsonrpc\":\"2.0\",\n",
            b" \r\n",
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\r\n",
        ];
        for line in sent {
            client.write_all(line).await.unwrap();
        }
        client.shutdown().await.unwrap();
        let mut out = String::new();
        client.read_to_string(&mut out).await.unwrap();
        task.await.unwrap().unwrap();
        let told: Vec<Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let codes: Vec<_> = told.iter().map(|a| a["error"]["code"].clone()).collect();
        let wanted = json!([-32600, -32600, -32700, -32700, null]);
        assert_eq!(json!(codes), wanted, "{out}");
        assert!(told[..4].iter().all(|a| a["id"].is_null()), "{out}");
        assert_eq!(told[4]["id"], 2, "{out}");
    }

    /// A request that breaks the rules of JSON-RPC is not served. Its answer carries its id, where that is one.
    #[tokio::test]
    async fn a_request_without_its_version_or_its_method_is_refused_by_its_id() {
        let call = r#""method":"tools/call","params":{"name":"weapon_summary"}}"#;
        let sent = [
            (r#"{"jsonrpc":"2.0","id":3}"#.into(), json!(3)),
            (
                r#"{"jsonrpc":"2.0","id":"c","method":5}"#.into(),
                json!("c"),
            ),
            (r#"{"jsonrpc":"2.0","method":1}"#.into(), Value::Null),
            (r#"{"jsonrpc":"2.0","id":[4]}"#.into(), Value::Null),
            (r#"{"id":5,"method":"ping"}"#.into(), json!(5)),
            (
                r#"{"jsonrpc":"1.0","id":6,"method":"ping"}"#.into(),
                json!(6),
            ),
            (format!(r#"{{"id":7,{call}"#), json!(7)),
        ];
        for (line, id) in sent {
            let mut out = Vec::new();
            run(state(), line.as_bytes(), &mut out).await.unwrap();
            let told: Value = serde_json::from_slice(&out).unwrap();
            assert_eq!(
                (&told["error"]["code"], &told["id"]),
                (&json!(-32600), &id),
                "{line}"
            );
        }
        let mut out = Vec::new();
        let note: &[u8] = br#"{"method":"notifications/initialized"}"#;
        run(state(), note, &mut out).await.unwrap();
        assert!(out.is_empty(), "a notification is not answered");
    }

    #[tokio::test]
    async fn tools_call_wraps_the_answer_of_a_tool() {
        let s = state();
        let call = |name: &str, args: Value| {
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call",
                   "params":{"name":name,"arguments":args}})
        };
        let req = call("weapon_describe", json!({"id":"local-say-sh"}));
        let resp = handle(&s, &req).await.unwrap();
        assert_eq!(resp["result"]["isError"], false);
        let req = call("weapon_invoke", json!({"id":"local-say-sh","args":["x"]}));
        let resp = handle(&s, &req).await.unwrap();
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("said x"), "got: {text}");
        let wrong = "0".repeat(64);
        let args = json!({"id":"local-say-sh","args":["x"],"expect":wrong});
        let resp = handle(&s, &call("weapon_invoke", args)).await.unwrap();
        assert_eq!(resp["result"]["isError"], true);
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("not the one you expect"), "got: {text}");
        let resp = handle(&s, &call("weapon_manifest", json!({})))
            .await
            .unwrap();
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("not_covered"), "got: {text}");
        let before: Value = serde_json::from_str(text).unwrap();
        let (text, failed) = call_tool(&s, "weapon_providers", &json!({})).await;
        assert!(!failed && text.contains("Nobody was asked"), "got: {text}");
        let args = json!({ "before": before });
        let (text, failed) = call_tool(&s, "weapon_drift", &args).await;
        let told: Value = serde_json::from_str(&text).unwrap();
        assert_eq!((failed, &told["drifted"]), (false, &json!(false)), "{told}");
        let req = call("weapon_invoke", json!({"id":"nope"}));
        let resp = handle(&s, &req).await.unwrap();
        assert_eq!(resp["result"]["isError"], true);
    }

    #[tokio::test]
    async fn exec_runs_with_the_token() {
        let mut cfg = (*state().cfg).clone();
        cfg.modes.exec = true;
        cfg.exec_token = TOKEN.into();
        let args = json!({"command":"printf ok","token":TOKEN});
        let (text, is_error) = call_tool(&AppState::new(cfg), "weapon_exec", &args).await;
        assert!(!is_error);
        assert!(text.contains("\"ok\""), "got: {text}");
    }

    #[tokio::test]
    async fn whoever_guessed_too_often_waits() {
        use crate::app::tests::{guessed, with_a_recipe, MANY};
        let state = with_a_recipe();
        guessed(&state).await;
        let args = json!({"command":"printf ok","token":TOKEN});
        let (text, is_error) = call_tool(&state, "weapon_exec", &args).await;
        assert!(is_error && text.contains(MANY), "{text}");
    }

    /// The site's lab answers these lines with its own model of `run` and `handle`.
    #[tokio::test]
    async fn the_rpc_lab_agrees() {
        let all: Value =
            serde_json::from_str(include_str!("../../../tests/lab-vectors.json")).unwrap();
        let root = std::env::temp_dir().join(format!("weapon-rpc-lab-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for case in all["rpc"].as_array().unwrap() {
            let state = AppState::new(weapon_core::Config {
                root: root.clone(),
                audit_log: root.join("audit.jsonl"),
                ..Default::default()
            });
            let mut out = Vec::new();
            let line = case["in"].as_str().unwrap();
            run(state, line.as_bytes(), &mut out).await.unwrap();
            let reply: Value = serde_json::from_slice(&out).unwrap_or_default();
            let wanted = &case["out"];
            assert_eq!(reply["id"], wanted["id"], "{line}");
            assert_eq!(reply["error"]["code"], wanted["code"], "{line}");
            let result = &reply["result"];
            assert_eq!(result["protocolVersion"], wanted["version"], "{line}");
            assert_eq!(result["isError"], wanted["failed"], "{line}");
            if let Some(tools) = wanted["tools"].as_array() {
                let names = result["tools"].as_array().unwrap().iter();
                assert!(names.map(|t| &t["name"]).eq(tools), "{line}");
            }
            if !wanted["text"].is_null() {
                assert_eq!(result["content"][0]["text"], wanted["text"], "{line}");
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn an_agent_checks_a_script_and_reads_its_functions() {
        let state = AppState::new(weapon_core::Config {
            root: std::env::temp_dir().join("weapon-no-such-root"),
            ..Default::default()
        });
        let bad = json!({ "script": "let = 1" });
        let (said, failed) = call_tool(&state, "weapon_rhai_check", &bad).await;
        assert!(!failed && said.contains("\"ok\":false"), "{said}");
        let (said, _) = call_tool(&state, "weapon_rhai_functions", &json!({})).await;
        let invoke = "invoke(id, args = [], expect = none) -> string";
        assert!(said.contains(invoke), "{said}");
    }

    /// The same state, with a log of its own.
    fn logged() -> AppState {
        let mut cfg = (*state().cfg).clone();
        cfg.audit_log = cfg.root.join("audit.jsonl");
        AppState::new(cfg)
    }

    #[tokio::test]
    async fn an_invocation_that_is_mistyped_runs_nothing() {
        let s = logged();
        for (wrong, word) in crate::app::tests::mistyped("local-say-sh") {
            let (said, failed) = call_tool(&s, "weapon_invoke", &wrong).await;
            assert!(failed && said.contains(word), "{wrong}: {said}");
            let kept = crate::app::tests::last_refusal(&s, "invoke");
            assert_eq!(kept, json!({}), "nothing of what cannot be read");
        }
    }

    #[tokio::test]
    async fn a_recipe_gets_plain_words_and_a_refusal_is_logged_as_one() {
        use crate::app::tests::{answers, asked_of_a_recipe, keeps, with_a_recipe};
        let s = with_a_recipe();
        for (input, token, wanted) in asked_of_a_recipe() {
            let mut asked = input.clone();
            asked["token"] = token.into();
            let (said, failed) = call_tool(&s, "weapon_invoke", &asked).await;
            let told = match failed {
                false => Ok(serde_json::from_str(&said).unwrap()),
                true => Err(said),
            };
            answers(&s, &input, wanted, told);
        }
        assert!(!keeps(&s, "\"token\""));
    }

    #[tokio::test]
    async fn an_operation_needs_its_modes_and_logs_only_what_it_read() {
        use crate::app::tests::{a_scan, keeps, last_refusal, looks, with_a_secret};
        for s in [looks(false, true), looks(true, false)] {
            for (name, input) in with_a_secret() {
                let (_, failed) = call_tool(&s, &format!("weapon_{name}"), &input).await;
                assert!(failed, "{name}");
            }
            assert!(!keeps(&s, "s3cret"));
            let (said, _) = call_tool(&s, "weapon_scan", &a_scan()).await;
            assert!(said.ends_with("mode is disabled"), "{said}");
            assert_eq!(last_refusal(&s, "scan")["remote"], "masscan");
            let (said, _) = call_tool(&s, "weapon_tools", &json!({ "remote": "masscan" })).await;
            assert!(said.ends_with("mode is disabled"), "{said}");
            assert_eq!(last_refusal(&s, "tools")["remote"], "masscan");
        }
    }

    #[tokio::test]
    async fn a_scan_that_is_cancelled_while_it_is_planned_is_not_started() {
        use crate::app::tests::{a_scan, nothing_started, plans, slow_scanner};
        let (s, seen) = slow_scanner();
        let mut client = Client::new(s.clone());
        let params = json!({ "name": "weapon_scan", "arguments": a_scan() });
        client
            .send(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params }))
            .await;
        plans(&seen).await;
        client
            .send(json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 1 } }))
            .await;
        nothing_started(&s, &seen).await;
    }

    #[tokio::test]
    #[should_panic(expected = "a fault of weapon")]
    async fn a_call_that_panics_is_not_lost_in_silence() {
        let call: Result<Answered, _> = tokio::spawn(async { panic!("a fault of weapon") }).await;
        answered(call, &mut HashMap::new());
    }

    /// Wait until the script has begun.
    async fn writes(state: &AppState) {
        while !state.cfg.audit_log.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A client of `run`: it writes lines and reads the answers one by one.
    struct Client {
        to: tokio::io::WriteHalf<tokio::io::DuplexStream>,
        from: tokio::io::Lines<BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>>,
        server: tokio::task::JoinHandle<anyhow::Result<()>>,
    }

    impl Client {
        fn new(state: AppState) -> Self {
            let (client, server) = tokio::io::duplex(1 << 16);
            let (from, to) = tokio::io::split(client);
            let (input, output) = tokio::io::split(server);
            Self {
                to,
                from: BufReader::new(from).lines(),
                server: tokio::spawn(run(state, input, output)),
            }
        }

        async fn send(&mut self, message: Value) {
            write_line(&mut self.to, &message).await.unwrap();
        }

        async fn script(&mut self, id: i64, script: &str) {
            let params = json!({ "name": "weapon_rhai", "arguments": { "script": script } });
            self.send(
                json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params }),
            )
            .await;
        }

        /// The next answer. The limit is longer than [`GRACE`] and than a busy script.
        async fn answer(&mut self) -> Option<Value> {
            let limit = std::time::Duration::from_secs(20);
            let line = tokio::time::timeout(limit, self.from.next_line()).await;
            let line = line.ok()?.unwrap()?;
            Some(serde_json::from_str(&line).unwrap())
        }
    }

    #[tokio::test]
    async fn a_ping_is_answered_while_a_script_runs_and_a_cancelled_one_ends() {
        let s = logged();
        let mut client = Client::new(s.clone());
        client.script(1, crate::app::tests::BUSY).await;
        client
            .send(json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }))
            .await;
        let first = client
            .answer()
            .await
            .expect("an answer while the script runs");
        assert_eq!(first["id"], 2);
        writes(&s).await;
        // Nobody asked number 9, so nothing ends by its name.
        client
            .send(json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 9 } }))
            .await;
        client
            .send(json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }))
            .await;
        assert_eq!(client.answer().await.unwrap()["id"], 2);
        assert!(!crate::app::tests::rests(&s).await, "it ended");
        client
            .send(json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 1 } }))
            .await;
        assert!(crate::app::tests::rests(&s).await, "the script goes on");
        // It gets no answer, and the next call gets its own.
        client.script(3, "41 + 1").await;
        let told = client.answer().await.unwrap();
        assert_eq!(told["id"], 3);
        let text = told["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("42"), "{text}");
    }

    #[tokio::test]
    async fn answers_come_whole_however_many_calls_run() {
        let mut client = Client::new(logged());
        let most = 3 * MOST_CALLS as i64;
        for id in 0..most {
            client
                .script(id, r#"let s = "x"; s.pad(9000, 'x'); s"#)
                .await;
        }
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..most {
            let told = client.answer().await.unwrap();
            let text = told["result"]["content"][0]["text"].as_str().unwrap();
            assert!(text.len() > 9000);
            seen.insert(told["id"].as_i64().unwrap());
        }
        assert!(seen.into_iter().eq(0..most));
    }

    #[tokio::test]
    async fn a_script_ends_after_its_client_closed_the_input() {
        let s = logged();
        let mut client = Client::new(s.clone());
        client.script(1, crate::app::tests::BUSY).await;
        writes(&s).await;
        client.to.shutdown().await.unwrap();
        let told = client
            .answer()
            .await
            .expect("an answer before the script's own end");
        let text = told["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("terminated"), "{text}");
        client.server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_call_without_arguments_has_none() {
        for params in [
            json!({ "name": "weapon_engagement" }),
            json!({ "name": "weapon_engagement", "arguments": null }),
        ] {
            let asked = json!({ "id": 1, "method": "tools/call", "params": params });
            let told = handle(&logged(), &asked).await.unwrap();
            assert_eq!(told["result"]["isError"], false, "{told}");
        }
    }

    #[tokio::test]
    async fn a_script_that_is_missing_or_mistyped_is_an_error() {
        for tool in ["weapon_rhai", "weapon_rhai_check"] {
            for (wrong, word) in [
                (json!({}), "`script`"),
                (json!({ "script": 7 }), "7"),
                (json!({ "script": "1", "scirpt": "2" }), "`scirpt`"),
            ] {
                let (said, failed) = call_tool(&logged(), tool, &wrong).await;
                assert!(failed && said.contains(word), "{tool} {wrong}: {said}");
            }
        }
    }
}
