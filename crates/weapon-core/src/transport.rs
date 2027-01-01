//! How a federated server is reached. [`crate::remote`] judges what may be asked, the same for
//! every server; a transport only carries the question and the answer.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::audit::Audit;
use crate::config::{env_text, RemoteMcp};
use crate::program::Programs;

pub(crate) const PROTOCOL_VERSION: &str = "2025-06-18";
/// The longest reply that is read, so a server cannot exhaust memory.
pub(crate) const MAX_REPLY: u64 = 16 << 20;
/// The questions a server is met with: `initialize`, the word that it was heard, and its tools, whose
/// pages count as one. Each has the `timeout_seconds` of its entry.
pub const MEETING: u64 = 3;
/// How the `url` of a server inside weapon begins; its name follows.
pub const LOCAL: &str = "local:";

/// The way to one MCP server. Its errors need not name the server.
pub trait Transport: Send {
    /// Ask `initialize`, `tools/list` or `tools/call` and give back the `result` of the reply. A tool
    /// that refuses answers with `isError`. An `Err` says nothing about whether the tool ran.
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String>;

    /// The server answered `initialize` with this.
    fn greeted(&mut self, _hello: &Value) -> Result<(), String> {
        Ok(())
    }

    /// Whether the last question may have reached the server. Only a connection that was never made is
    /// a no.
    fn sent(&self) -> bool {
        true
    }

    /// Whether the server has to be met, and its tools judged, anew before the next question.
    fn lost(&self) -> bool {
        false
    }
}

/// Opens the way to a server inside weapon. It is called each time the server is met, with its
/// entry of the configuration, who asks and the log of the one that asks. A server that writes to the log or
/// starts something takes this one, so that both end when weapon is told to stop.
pub type Open =
    Arc<dyn Fn(&RemoteMcp, &str, &Audit) -> Result<Box<dyn Transport>, String> + Send + Sync>;

/// The servers inside weapon, by name. The program puts them in; a configuration file cannot.
#[derive(Clone, Default)]
pub struct Locals(BTreeMap<String, Open>);

impl Locals {
    pub fn add(&mut self, name: &str, open: Open) {
        self.0.insert(name.into(), open);
    }

    pub(crate) fn knows(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
}

impl fmt::Debug for Locals {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

/// The way that an entry names: its `command`, or its `url`. No program is started and nobody is asked.
pub(crate) fn open(
    cfg: &RemoteMcp,
    locals: &Locals,
    programs: &Programs,
    trees: &[PathBuf],
    (audit, caller): (&Audit, &str),
) -> Result<Box<dyn Transport>, String> {
    if !cfg.command.is_empty() {
        return Ok(Box::new(programs.way(cfg, trees, audit, caller)));
    }
    let Some(name) = cfg.url.strip_prefix(LOCAL) else {
        return Ok(Box::new(Http::new(cfg)?));
    };
    let open = locals.0.get(name).ok_or_else(|| {
        let names: Vec<_> = locals.0.keys().map(String::as_str).collect();
        let names = if names.is_empty() {
            "none".into()
        } else {
            names.join(", ")
        };
        format!("weapon has no local server `{name}`; it has {names}")
    })?;
    open(cfg, caller, audit)
}

/// How long an answer may take. The pages of a list of tools share the time of one question, because a
/// server may cut them into any number.
pub(crate) struct Clock {
    patience: Duration,
    /// When the first page of the tools was asked for.
    listing: Option<Instant>,
}

impl Clock {
    pub(crate) fn of(cfg: &RemoteMcp) -> Self {
        Self {
            patience: Duration::from_secs(cfg.hurry.unwrap_or(cfg.timeout_seconds)),
            listing: None,
        }
    }

    /// How long the next answer may take.
    pub(crate) fn left(&mut self, method: &str) -> Result<Duration, String> {
        if method != "tools/list" {
            self.listing = None;
            return Ok(self.patience);
        }
        let began = *self.listing.get_or_insert_with(Instant::now);
        let left = self.patience.saturating_sub(began.elapsed());
        let late = || format!("its list of tools took longer than {:?}", self.patience);
        (!left.is_zero()).then_some(left).ok_or_else(late)
    }
}

/// The result of a reply, or the error it tells.
pub(crate) fn outcome(method: &str, reply: &Value) -> Result<Value, String> {
    match reply.get("error") {
        Some(error) => Err(format!("{method}: {error}")),
        None => Ok(reply["result"].clone()),
    }
}

/// A server of its own, over HTTP.
struct Http {
    url: String,
    agent: ureq::Agent,
    clock: Clock,
    token: Option<String>,
    session: Option<String>,
    version: String,
    next_id: u64,
    /// Set when the server could not be reached or refused the connection's session.
    lost: bool,
    /// Cleared when no connection was made for the last question.
    sent: bool,
}

impl Http {
    fn new(cfg: &RemoteMcp) -> Result<Self, String> {
        if !cfg.url.starts_with("http://") {
            return Err("only http:// endpoints are supported; for a server that is a program, write `command` in place of `url`".into());
        }
        let token = if cfg.token_env.is_empty() {
            None
        } else {
            let missing = || format!("{} is not set", cfg.token_env);
            Some(env_text(&cfg.token_env)?.ok_or_else(missing)?)
        };
        Ok(Self {
            url: cfg.url.clone(),
            // A redirect would carry the token to another host.
            agent: ureq::AgentBuilder::new().redirects(0).build(),
            clock: Clock::of(cfg),
            token,
            session: None,
            version: PROTOCOL_VERSION.into(),
            next_id: 0,
            lost: false,
            sent: true,
        })
    }

    fn post(&mut self, body: &Value) -> Result<ureq::Response, String> {
        let left = self
            .clock
            .left(body["method"].as_str().unwrap_or_default())?;
        let mut request = self
            .agent
            .post(&self.url)
            .timeout(left)
            .set("Accept", "application/json, text/event-stream")
            .set("MCP-Protocol-Version", &self.version);
        if let Some(session) = &self.session {
            request = request.set("Mcp-Session-Id", session);
        }
        if let Some(token) = &self.token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        let sent = request.send_json(body);
        self.lost = sent.is_err();
        let none = [ureq::ErrorKind::ConnectionFailed, ureq::ErrorKind::Dns];
        self.sent = !sent.as_ref().is_err_and(|e| none.contains(&e.kind()));
        let response = sent.map_err(|e| e.to_string())?;
        if let Some(session) = response.header("Mcp-Session-Id") {
            self.session = Some(session.into());
        }
        Ok(response)
    }
}

impl Transport for Http {
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let response = self.post(&body)?;
        let stream = response.content_type() == "text/event-stream";
        let reply = read_reply(&mut response.into_reader(), id, stream)
            .map_err(|e| format!("{method}: {e}"))?;
        outcome(method, &reply)
    }

    fn greeted(&mut self, hello: &Value) -> Result<(), String> {
        if let Some(version) = hello["protocolVersion"].as_str() {
            self.version = version.into();
        }
        self.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .map(|_| ())
    }

    fn lost(&self) -> bool {
        self.lost
    }

    fn sent(&self) -> bool {
        self.sent
    }
}

/// Read the reply to request `id` from a JSON body or an event stream.
fn read_reply(body: &mut dyn Read, id: u64, stream: bool) -> Result<Value, String> {
    let body = BufReader::new(body.take(MAX_REPLY));
    if !stream {
        let told = serde_json::from_reader(body);
        return told.map_err(|e| format!("{e} (at most 16 MiB of a reply are read)"));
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
    Err("the stream ended without a reply (at most 16 MiB of it are read)".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry with a command leads to its program, and nothing starts or is noted before a question.
    #[test]
    fn a_command_is_a_way_that_asks_nobody_yet() {
        let cfg = RemoteMcp {
            command: vec!["/bin/sh".into()],
            ..RemoteMcp::default()
        };
        let log = std::env::temp_dir().join(format!("weapon-way-{}", std::process::id()));
        let (locals, programs) = (Locals::default(), Programs::default());
        let way = open(&cfg, &locals, &programs, &[], (&Audit::new(&log), "test"));
        assert!(way.is_ok_and(|way| !way.lost()));
        assert!(!log.exists());
    }

    /// The pages of a list share one time, and the next question has the whole of it again.
    #[test]
    fn the_pages_of_a_list_have_the_time_of_one_question() {
        let mut way = Clock::of(&RemoteMcp {
            timeout_seconds: 5,
            ..RemoteMcp::default()
        });
        let first = way.left("tools/list").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        assert!(way.left("tools/list").unwrap() + Duration::from_millis(20) <= first);
        way.listing = Instant::now().checked_sub(way.patience);
        let why = way.left("tools/list").unwrap_err();
        assert_eq!(why, "its list of tools took longer than 5s");
        assert_eq!(way.left("tools/call"), Ok(way.patience));
        assert!(way.left("tools/list").is_ok());
    }

    /// Nothing listens on the first port of this machine, so no connection is ever made there.
    #[test]
    fn a_question_without_a_connection_is_known_not_to_be_sent() {
        let mut way = Http::new(&RemoteMcp {
            url: "http://127.0.0.1:1/mcp".into(),
            timeout_seconds: 10,
            ..RemoteMcp::default()
        })
        .unwrap();
        assert!(way.sent() && !way.lost());
        assert!(way.request("tools/call", json!({})).is_err());
        assert!(!way.sent() && way.lost());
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
    }
}
