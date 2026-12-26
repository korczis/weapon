//! A client for federated MCP servers over HTTP.
//!
//! Each neighbour stays its own process with its own licence, scope and policy;
//! weapon only calls the tools it publishes. A tool runs when its server marks it
//! read-only, or when the operator lists it in `allow` for that endpoint.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::audit::Audit;
use crate::capability::Danger;
use crate::config::{Config, RemoteMcp};

const PROTOCOL_VERSION: &str = "2025-06-18";
/// The longest reply that is read, so a server cannot exhaust memory.
const MAX_REPLY: u64 = 16 * 1024 * 1024;
/// The most pages of a tool list that are read, so a repeated cursor ends.
const MAX_PAGES: usize = 50;

/// A tool a remote server publishes.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub danger: Danger,
    /// Whether weapon's configuration lets it run.
    pub permitted: bool,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// Whoever can answer a tool call: the real servers, or a stand-in in a test.
pub trait Caller {
    /// The tool's danger, or why it may not be called.
    fn check(&mut self, remote: &str, tool: &str) -> Result<Danger, String>;
    /// Call the tool. Implementations must refuse what [`Caller::check`] refuses.
    fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String>;
}

/// An absent annotation means what the MCP specification says it means: the
/// tool may write, and may destroy.
fn danger_of(tool: &Value) -> Danger {
    let hint = |name: &str| tool["annotations"][name].as_bool();
    match (hint("readOnlyHint"), hint("destructiveHint")) {
        (Some(true), _) => Danger::Low,
        (_, Some(false)) => Danger::Medium,
        _ => Danger::High,
    }
}

/// One connected MCP server.
struct Remote {
    cfg: RemoteMcp,
    agent: ureq::Agent,
    token: Option<String>,
    session: Option<String>,
    version: String,
    next_id: u64,
    tools: BTreeMap<String, Tool>,
}

impl Remote {
    fn connect(cfg: &RemoteMcp) -> Result<Self, String> {
        if !cfg.url.starts_with("http://") {
            return Err(format!(
                "{}: only http:// endpoints are supported",
                cfg.name
            ));
        }
        let token = if cfg.token_env.is_empty() {
            None
        } else {
            let missing = |_| format!("{}: {} is not set", cfg.name, cfg.token_env);
            Some(std::env::var(&cfg.token_env).map_err(missing)?)
        };
        let mut remote = Self {
            cfg: cfg.clone(),
            // A redirect would carry the token to another host.
            agent: ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(Duration::from_secs(cfg.timeout_seconds))
                .build(),
            token,
            session: None,
            version: PROTOCOL_VERSION.into(),
            next_id: 0,
            tools: BTreeMap::new(),
        };
        remote.handshake()?;
        remote.load_tools()?;
        Ok(remote)
    }

    fn handshake(&mut self) -> Result<(), String> {
        let hello = self.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "weapon", "version": env!("CARGO_PKG_VERSION") }
            }),
        )?;
        if let Some(version) = hello["protocolVersion"].as_str() {
            self.version = version.into();
        }
        self.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(())
    }

    fn load_tools(&mut self) -> Result<(), String> {
        let mut params = json!({});
        for _ in 0..MAX_PAGES {
            let page = self.request("tools/list", params)?;
            for tool in page["tools"].as_array().into_iter().flatten() {
                let name = tool["name"].as_str().unwrap_or_default().to_string();
                let danger = danger_of(tool);
                let entry = Tool {
                    description: tool["description"].as_str().unwrap_or_default().into(),
                    permitted: danger == Danger::Low || self.cfg.allow.contains(&name),
                    input_schema: tool["inputSchema"].clone(),
                    danger,
                    name: name.clone(),
                };
                self.tools.insert(name, entry);
            }
            match page["nextCursor"].as_str() {
                Some(cursor) => params = json!({ "cursor": cursor }),
                None => return Ok(()),
            }
        }
        Err(format!("{}: the tool list does not end", self.cfg.name))
    }

    fn post(&mut self, body: &Value) -> Result<ureq::Response, String> {
        let mut request = self
            .agent
            .post(&self.cfg.url)
            .set("Accept", "application/json, text/event-stream")
            .set("MCP-Protocol-Version", &self.version);
        if let Some(session) = &self.session {
            request = request.set("Mcp-Session-Id", session);
        }
        if let Some(token) = &self.token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        let response = request
            .send_json(body)
            .map_err(|e| format!("{}: {e}", self.cfg.name))?;
        if let Some(session) = response.header("Mcp-Session-Id") {
            self.session = Some(session.into());
        }
        Ok(response)
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let response = self.post(&body)?;
        let stream = response.content_type() == "text/event-stream";
        let reply = read_reply(&mut response.into_reader(), id, stream)
            .map_err(|e| format!("{}: {method}: {e}", self.cfg.name))?;
        match reply.get("error") {
            Some(error) => Err(format!("{}: {method}: {error}", self.cfg.name)),
            None => Ok(reply["result"].clone()),
        }
    }

    fn permitted(&self, tool: &str) -> Result<Danger, String> {
        let name = &self.cfg.name;
        match self.tools.get(tool) {
            None => Err(format!("{name} has no tool `{tool}`")),
            Some(t) if !t.permitted => Err(format!(
                "`{tool}` can change something and is not in `allow` for {name}"
            )),
            Some(t) => Ok(t.danger),
        }
    }

    fn call(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
        self.permitted(tool)?;
        let result = self.request("tools/call", json!({ "name": tool, "arguments": args }))?;
        let value = content(&result);
        if result["isError"] == true {
            return Err(value
                .as_str()
                .map_or_else(|| value.to_string(), String::from));
        }
        Ok(value)
    }
}

/// The structured content of a tool result, else its text, parsed when it is JSON.
fn content(result: &Value) -> Value {
    if let Some(value) = result.get("structuredContent") {
        return value.clone();
    }
    let blocks = result["content"].as_array().into_iter().flatten();
    let text: Vec<&str> = blocks.filter_map(|b| b["text"].as_str()).collect();
    let text = text.join("\n");
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}

/// Read the reply to request `id` from a JSON body or an event stream.
fn read_reply(body: &mut dyn Read, id: u64, stream: bool) -> Result<Value, String> {
    let body = BufReader::new(body.take(MAX_REPLY));
    if !stream {
        return serde_json::from_reader(body).map_err(|e| e.to_string());
    }
    let mut data = String::new();
    for line in body.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if let Some(part) = line.strip_prefix("data:") {
            data.push_str(part.trim_start());
            data.push('\n');
        } else if line.is_empty() {
            // Progress and log messages share the stream with the reply.
            match serde_json::from_str::<Value>(&data) {
                Ok(message) if message["id"] == id => return Ok(message),
                _ => data.clear(),
            }
        }
    }
    Err("the stream ended without a reply".into())
}

/// Every configured server, connected when it is first used.
pub struct Hub {
    endpoints: Vec<RemoteMcp>,
    open: BTreeMap<String, Remote>,
    orchestrate: bool,
    audit: Audit,
    caller: String,
}

impl Hub {
    pub fn new(cfg: &Config, audit: Audit, caller: &str) -> Self {
        Self {
            endpoints: cfg.federation.clone(),
            open: BTreeMap::new(),
            orchestrate: cfg.modes.orchestrate,
            audit,
            caller: caller.into(),
        }
    }

    fn remote(&mut self, name: &str) -> Result<&mut Remote, String> {
        if !self.open.contains_key(name) {
            let endpoint = self.endpoints.iter().find(|e| e.name == name);
            let endpoint = endpoint.ok_or_else(|| format!("no federated server `{name}`"))?;
            let remote = Remote::connect(endpoint)?;
            self.open.insert(name.into(), remote);
        }
        Ok(self.open.get_mut(name).expect("inserted above"))
    }

    /// The tools a server publishes, with what weapon would let run.
    pub fn tools(&mut self, remote: &str) -> Result<Vec<Tool>, String> {
        Ok(self.remote(remote)?.tools.values().cloned().collect())
    }
}

impl Caller for Hub {
    fn check(&mut self, remote: &str, tool: &str) -> Result<Danger, String> {
        if !self.orchestrate {
            return Err("orchestrate mode is disabled".into());
        }
        self.remote(remote)?.permitted(tool)
    }

    fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
        self.check(remote, tool)?;
        let detail = json!({ "remote": remote, "tool": tool, "args": args });
        self.audit.record("remote.call", &self.caller, detail);
        let empty = Value::Object(Map::new());
        let args = if args.is_null() { &empty } else { args };
        self.remote(remote)?.call(tool, args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Answers each request with the next canned reply and keeps what it was sent.
    fn server(replies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for reply in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut head, mut length) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                    head.push_str(&line);
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                log.lock()
                    .unwrap()
                    .push(format!("{head}\n{}", String::from_utf8(body).unwrap()));
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        (url, seen)
    }

    fn http(kind: &str, extra: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{extra}Connection: close\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    fn reply(id: u64, result: Value) -> String {
        let body = json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string();
        http("application/json", "", &body)
    }

    fn hello() -> Vec<String> {
        let body = json!({ "id": 1, "result": { "protocolVersion": "2025-03-26" } }).to_string();
        vec![
            http("application/json", "Mcp-Session-Id: s-1\r\n", &body),
            "HTTP/1.1 202 Accepted\r\nConnection: close\r\nContent-Length: 0\r\n\r\n".into(),
        ]
    }

    fn listing() -> Value {
        json!({ "tools": [
            { "name": "plan", "description": "Plan", "annotations": { "readOnlyHint": true } },
            { "name": "scan", "annotations": { "readOnlyHint": false, "destructiveHint": false } },
            { "name": "wipe" }
        ] })
    }

    fn hub(url: &str, allow: &[&str], token_env: &str) -> (Hub, std::path::PathBuf) {
        let unique = url.replace(|c: char| !c.is_ascii_alphanumeric(), "");
        let path = std::env::temp_dir().join(format!("weapon-hub-{unique}{token_env}.jsonl"));
        let _ = std::fs::remove_file(&path);
        let cfg = Config {
            federation: vec![RemoteMcp {
                name: "m".into(),
                url: url.into(),
                allow: allow.iter().map(|s| s.to_string()).collect(),
                token_env: token_env.into(),
                timeout_seconds: 5,
                ..RemoteMcp::default()
            }],
            ..Config::default()
        };
        (Hub::new(&cfg, Audit::new(&path), "test"), path)
    }

    #[test]
    fn connects_lists_and_calls() {
        let mut replies = hello();
        replies.push(reply(2, listing()));
        replies.push(reply(3, json!({ "structuredContent": { "probes": 4 } })));
        let (url, seen) = server(replies);
        std::env::set_var("WEAPON_TEST_REMOTE_TOKEN", "t-1");
        let (mut hub, audit) = hub(&url, &["scan"], "WEAPON_TEST_REMOTE_TOKEN");
        let tools = hub.tools("m").unwrap();
        let brief: Vec<_> = tools
            .iter()
            .map(|t| (&*t.name, t.danger, t.permitted))
            .collect();
        assert_eq!(
            brief,
            [
                ("plan", Danger::Low, true),
                ("scan", Danger::Medium, true),
                ("wipe", Danger::High, false)
            ]
        );
        assert_eq!(
            hub.call("m", "plan", &Value::Null).unwrap(),
            json!({ "probes": 4 })
        );
        let seen = seen.lock().unwrap();
        assert!(seen[0].contains("Bearer t-1") && !seen[0].contains("s-1"));
        assert!(seen[3].contains("s-1") && seen[3].contains("2025-03-26"));
        assert!(seen[3].contains(r#""arguments":{}"#));
        let audit = std::fs::read_to_string(audit).unwrap();
        assert!(audit.contains("remote.call") && !audit.contains("t-1"));
    }

    #[test]
    fn a_tool_that_writes_needs_the_operator() {
        let mut replies = hello();
        replies.push(reply(2, listing()));
        let (url, seen) = server(replies);
        let (mut hub, _) = hub(&url, &[], "");
        assert!(hub
            .call("m", "scan", &json!({}))
            .unwrap_err()
            .contains("not in `allow`"));
        assert!(hub.check("m", "wipe").is_err());
        assert!(hub.check("m", "nope").unwrap_err().contains("no tool"));
        // A refused call is never sent.
        assert_eq!(seen.lock().unwrap().len(), 3);
    }

    #[test]
    fn refusals_of_the_server_are_errors() {
        let mut replies = hello();
        replies.push(reply(2, listing()));
        let refused = json!({ "isError": true, "structuredContent": { "code": "scope_denied" } });
        replies.push(reply(3, refused));
        let text = json!({ "isError": true, "content": [{ "text": "plain" }] });
        replies.push(reply(4, text));
        let error = json!({ "id": 5, "error": { "message": "broken" } }).to_string();
        replies.push(http("application/json", "", &error));
        replies.push(http("text/event-stream", "", "data: {}\n\n"));
        let (url, _) = server(replies);
        let (mut hub, _) = hub(&url, &[], "");
        assert!(hub
            .call("m", "plan", &json!({}))
            .unwrap_err()
            .contains("scope_denied"));
        assert_eq!(hub.call("m", "plan", &json!({})).unwrap_err(), "plain");
        assert!(hub
            .call("m", "plan", &json!({}))
            .unwrap_err()
            .contains("broken"));
        let cut = hub.call("m", "plan", &json!({})).unwrap_err();
        assert!(cut.contains("without a reply"));
        // The server is gone by now.
        assert!(hub.call("m", "plan", &json!({})).is_err());
    }

    #[test]
    fn a_tool_list_that_never_ends_is_refused() {
        let mut replies = hello();
        for id in 0..MAX_PAGES as u64 {
            replies.push(reply(id + 2, json!({ "tools": [], "nextCursor": "again" })));
        }
        let (url, _) = server(replies);
        let (mut hub, _) = hub(&url, &[], "");
        assert!(hub.tools("m").unwrap_err().contains("does not end"));
    }

    #[test]
    fn configuration_mistakes_are_named() {
        let (mut closed, _) = hub("http://127.0.0.1:1/mcp", &[], "");
        assert!(closed.tools("m").is_err());
        let (mut https, _) = hub("https://example.org/mcp", &[], "");
        assert!(https.tools("m").unwrap_err().contains("only http://"));
        let (mut unset, _) = hub("http://127.0.0.1:1/mcp", &[], "WEAPON_TEST_UNSET");
        assert!(unset
            .tools("m")
            .unwrap_err()
            .contains("WEAPON_TEST_UNSET is not set"));
        assert!(unset
            .tools("other")
            .unwrap_err()
            .contains("no federated server"));
        unset.orchestrate = false;
        assert!(unset.check("m", "plan").unwrap_err().contains("disabled"));
    }

    #[test]
    fn replies_are_read_from_streams_and_bodies() {
        let stream = "event: message\ndata: {\"method\":\"progress\"}\n\n\
                      data: {\"id\":7,\ndata: \"result\":1}\n\n";
        assert_eq!(
            read_reply(&mut stream.as_bytes(), 7, true).unwrap()["result"],
            1
        );
        assert!(read_reply(&mut stream.as_bytes(), 8, true)
            .unwrap_err()
            .contains("without a reply"));
        assert!(read_reply(&mut &b"\xff\n"[..], 7, true).is_err());
        assert!(read_reply(&mut &b"no"[..], 7, false).is_err());
        assert_eq!(
            content(&json!({ "content": [{ "text": "{\"a\":1}" }] })),
            json!({ "a": 1 })
        );
    }
}
