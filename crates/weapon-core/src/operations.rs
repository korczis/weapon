//! What weapon does with its neighbours, once: HTTP, MCP and Rhai are derived from [`OPERATIONS`], and
//! the commands, written by hand, call the same entries. All four pass the same gates, because there
//! is one way in: [`Desk::run`].

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::audit::{Audit, Ending, Start};
use crate::cases::form;
use crate::catalogue::{self, Chosen, Search, AT_ONCE};
use crate::config::{Config, JobEvents};
use crate::correlation::{correlate, VENDOR_TIME_CAP};
use crate::engagement::{Action, Engagement};
use crate::evidence;
use crate::findings;
use crate::images;
use crate::jobs;
use crate::library::{hash, Library};
use crate::lookup::{Lookup, Question};
use crate::manifest::{drift, Manifest};
use crate::observation::{Observation, Provenance, TimeSpan};
use crate::providers;
use crate::reactor::{Limits, Reactor};
use crate::remote::{Caller, Effect, Hub};
use crate::rhai_engine::on_its_stack;

/// The modes that have to be on. [`Desk::run`] asks for them before the operation, for every caller,
/// and the documents, the OpenAPI document and the page read them here. In JSON it is the list of
/// the modes. Modelled in `lean/Weapon/Tools.lean`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Needs {
    /// It runs, and its answer shows neither a neighbour nor the engagement.
    Orchestrate,
    /// Its answer, or its refusal, shows a neighbour or the engagement.
    Introspect,
}

impl Needs {
    /// The names of the modes, in the order they are asked for.
    pub fn modes(self) -> &'static [&'static str] {
        match self {
            Self::Orchestrate => &["orchestrate"],
            Self::Introspect => &["introspect", "orchestrate"],
        }
    }

    /// Refuses a caller while one of the modes is off.
    pub fn met(self, cfg: &Config) -> Result<(), String> {
        match self {
            Self::Orchestrate => cfg.may_run(),
            Self::Introspect => cfg.may_look().and_then(|()| cfg.may_run()),
        }
    }
}

impl Serialize for Needs {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.modes().serialize(to)
    }
}

/// One operation: how it is called, what it takes and what it does.
#[derive(Serialize)]
pub struct Operation {
    pub name: &'static str,
    pub about: &'static str,
    pub effect: Effect,
    pub needs: Needs,
    /// The JSON Schema of its input, with an example.
    #[serde(serialize_with = "called")]
    pub input: fn() -> Value,
    #[serde(skip)]
    run: fn(&Desk, &Self, Value) -> Result<Value, String>,
}

fn called<S: serde::Serializer>(input: &fn() -> Value, to: S) -> Result<S::Ok, S::Error> {
    input().serialize(to)
}

pub const OPERATIONS: &[Operation] = &[
    Operation {
        name: "tools",
        about: "The tools of one joined server page by page: what each does, its schema, its hash and whether the operator approved it. To look for a tool, ask find_tools",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &["remote"],
                json!({
                    "remote": text("The server's name in the configuration"),
                    "after": { "type": "integer", "minimum": 0, "default": 0,
                        "description": "`next` of the page before" },
                }),
                json!({ "remote": "waveglass" }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::tools),
    },
    Operation {
        name: "find_tools",
        about: "Search the tools of the joined servers that you may call; each comes with one short line, which is untrusted text of its server",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &[],
                json!({
                    "words": text("Words that its id or its description holds, all of them"),
                    "remote": text("Only this server"),
                    "all": { "type": "boolean", "description":
                        "Also those that may not be called, such as one the operator has not approved" },
                    "after": { "type": "integer", "minimum": 0, "default": 0,
                        "description": "`next` of the page before" },
                }),
                json!({ "words": "spectrum" }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::find_tools),
    },
    Operation {
        name: "read_tools",
        about: "The whole contract of a few tools that find_tools named: schemas, effect, hash, and why one may not be called; call them with call",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &["tools"],
                json!({ "tools": { "type": "array", "minItems": 1, "maxItems": AT_ONCE,
                    "items": { "type": "string" }, "description": "Ids, as server/tool" } }),
                json!({ "tools": ["waveglass/spectrum"] }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::read_tools),
    },
    Operation {
        name: "call",
        about: "Call a tool of a joined server that the operator approved; one that changes something has to be in `allow`, one that may reach the network is refused",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: || {
            object(
                &["remote", "tool"],
                json!({
                    "remote": text("The server's name in the configuration"),
                    "tool": text("The tool's name"),
                    "args": { "type": "object", "description": "The tool's own arguments" },
                }),
                json!({ "remote": "waveglass", "tool": "spectrum", "args": { "points": 128 } }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::call),
    },
    Operation {
        name: "scan",
        about: "Run one scan inside the engagement of the configuration, or only plan it",
        effect: Effect::Emit,
        needs: Needs::Introspect,
        input: || {
            // One address or network holds no comma, so a form may take a list with commas.
            let one = json!({ "type": "string", "pattern": r"^[^,\s]+$" });
            let list = |about: &str| json!({ "type": "array", "items": one, "description": about });
            let action = json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["targets", "ports", "rate", "seconds"],
                "properties": {
                    "targets": list("IPv4 networks, ranges or addresses"),
                    "exclude": list("Addresses inside them to leave out"),
                    "ports": text("Such as 80,443,8000-8099,U:53"),
                    "rate": { "type": "integer", "description": "Packets per second" },
                    "seconds": { "type": "integer", "description": "The longest it may take" },
                    "offline": { "type": "boolean", "description": "Do everything except transmit" },
                },
            });
            object(
                &["remote", "action"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "action": action,
                    "plan": { "type": "boolean", "description":
                        "Only say what it would do; a flow also names its `steps`, each with its `scanner`, `ports` and `rate`" },
                }),
                json!({ "remote": "masscan", "plan": true, "action": {
                    "targets": ["192.0.2.0/28"], "ports": "80,443", "rate": 100, "seconds": 60 } }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::scan),
    },
    Operation {
        name: "jobs",
        about: "The jobs a scanner lists, in its order, and which of them are not over",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &["remote"],
                json!({ "remote": text("The scanner's name in the configuration") }),
                json!({ "remote": "masscan" }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::jobs),
    },
    Operation {
        name: "records",
        about: "One page of what a job found, also of an old job whose events the scanner forgot; its texts are untrusted",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &["remote", "job"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "job": text("The job's id, from the answer of scan or jobs"),
                    "offset": { "type": "integer", "minimum": 0, "default": 0,
                        "description": "`next` of the page before" },
                }),
                json!({ "remote": "masscan", "job": "j-1" }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::records),
    },
    Operation {
        name: "engagement",
        about: "The engagement in force: what it grants and until when, or why there is none",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || object(&[], json!({}), json!({})),
        run: |desk, own, input| {
            desk.open(own, input, |desk, Nothing {}| {
                Ok(engagement(&desk.cfg.engagement, chrono::Utc::now()))
            })
        },
    },
    Operation {
        name: "stop",
        about: "Ask a scanner to cancel a job, and tell the state it then says; the job is over only when it says so",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: || {
            object(
                &["remote", "job"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "job": text("The job's id, from the answer of scan or jobs"),
                }),
                json!({ "remote": "masscan", "job": "j-1" }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::stop),
    },
    Operation {
        name: "events",
        about: "One page of what a scan found, after a cursor",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &["remote", "job"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "job": text("The job's id, from the answer of scan"),
                    "after": { "type": "integer", "description": "The cursor of the page before" },
                }),
                json!({ "remote": "masscan", "job": "j-1", "after": 0 }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::events),
    },
    Operation {
        name: "compare",
        about:
            "What opened, closed or gave no answer between two scans, and which hosts of the later answered alike (their texts are untrusted)",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &["remote", "before", "after"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "before": text("The id of the earlier job"),
                    "after": text("The id of the later job"),
                }),
                json!({ "remote": "masscan", "before": "j-1", "after": "j-2" }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::compare),
    },
    Operation {
        name: "library",
        about: "Ask a library that runs inside weapon; the questions share its memory",
        effect: Effect::Read,
        needs: Needs::Orchestrate,
        input: || {
            object(
                &["name", "questions"],
                json!({
                    "name": text("The library's name in the configuration"),
                    "questions": { "type": "array", "items": {}, "description": "Asked in turn, at most as many as the library allows" },
                }),
                json!({ "name": "survey", "questions": [{ "op": "ask", "question": "emissions",
                    "args": {}, "here": 0 }] }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::library),
    },
    Operation {
        name: "lookup",
        about: "Ask a passive program on this machine, such as whois or dig, about a name; registries, archives or name servers learn the name, and the answer is untrusted text",
        effect: Effect::Emit,
        needs: Needs::Orchestrate,
        input: || {
            object(
                &["tool", "target"],
                json!({
                    "tool": text("whois, dig, subfinder, gau or dnstwist; it has to be installed"),
                    "target": text("A host name, or for whois also an address; no URL"),
                }),
                json!({ "tool": "whois", "target": "example.com" }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::lookup),
    },
    Operation {
        name: "correlate",
        about: "Whether a radio sighting and a network one may be of one device: the score never passes 25 of 100, and nothing is sent",
        effect: Effect::Read,
        needs: Needs::Orchestrate,
        input: || {
            let sighting = |about: &str| {
                json!({
                    "type": "object", "description": about, "additionalProperties": false,
                    "required": ["source", "simulated", "clock_error"],
                    "properties": {
                        "source": text("Who saw it, such as waveglass"),
                        "simulated": { "type": "boolean", "description": "It comes from a simulator" },
                        "at": { "type": "integer", "minimum": 0, "description":
                            "When it was seen, in seconds; left out when nobody knows, as in a replay" },
                        "clock_error": { "type": "integer", "minimum": 0, "description":
                            "By how many seconds that clock may be wrong" },
                        "vendor": text("The maker of the device, if known"),
                        "model": text("Its model, if known"),
                    },
                })
            };
            object(
                &["radio", "network", "window"],
                json!({
                    "radio": sighting("What a radio receiver saw"),
                    "network": sighting("What a scan saw"),
                    "window": { "type": "integer", "minimum": 0, "description":
                        "The most seconds that may lie between the two" },
                }),
                json!({
                    "radio": { "source": "waveglass", "simulated": true, "at": 1000, "clock_error": 1,
                        "vendor": "acme", "model": "gate-9" },
                    "network": { "source": "masscan", "simulated": true, "at": 1006, "clock_error": 1,
                        "vendor": "acme", "model": "gate-9" },
                    "window": 30,
                }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::correlate),
    },
    Operation {
        name: "react",
        about: "Rehearse handlers on what a job has told so far: which would run and what they would call. What only reads is asked, nothing is changed",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &["remote", "job", "script"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "job": text("The job's id, from the answer of scan or jobs"),
                    "script": { "type": "string", "contentMediaType": "text/x-rhai", "description":
                        "The handlers, a Rhai script of on(name, handler)" },
                }),
                json!({ "remote": "masscan", "job": "j-1",
                    "script": "on(\"masscan.record\", |event| log(event.data.ip));" }),
            )
        },
        run: |desk, own, input| on_its_stack(|| desk.open(own, input, Desk::react))?,
    },
    Operation {
        name: "audit",
        about: concat!("Check the audit log: whether its chain is whole, what began and has no end, and whether it still holds a line that you noted. ", crate::limit_of_the_log!()),
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &[],
                json!({
                    "hash": { "type": "string", "pattern": "^[0-9a-fA-F]{64}$", "description":
                        "The hash of a line that you noted, such as `last.hash` of an earlier answer" },
                    "line": text("Instead of the hash, the noted line itself, exactly as it stood in the log"),
                }),
                json!({}),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::audit),
    },
    Operation {
        name: "providers",
        about: "Who does the work: the programs, libraries and joined servers, whether each is installed, configured, pinned and allowed, and when it last answered or failed; nobody is asked",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || object(&[], json!({}), json!({})),
        run: |desk, own, input| {
            desk.open(own, input, |desk, Nothing {}| {
                let seen = desk.audit.seen(&|| desk.waited());
                Ok(json!(providers::all(desk.cfg, seen, Utc::now())))
            })
        },
    },
    Operation {
        name: "manifest",
        about: "Every capability with its danger, the code that weapon does not read and the hash of what defines it, and one hash over all; it reads and runs nothing",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || object(&[], json!({}), json!({})),
        run: |desk, own, input| {
            desk.open(own, input, |desk, Nothing {}| {
                Manifest::of(desk.cfg).map(|made| json!(made))
            })
        },
    },
    Operation {
        name: "drift",
        about: "What was added, removed, changed or not read whole since a manifest, against the tree as it is now or a second manifest",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || {
            object(
                &["before"],
                json!({
                    "before": { "type": "object", "description": "The answer of manifest, kept from before" },
                    "after": { "type": "object", "description":
                        "A later answer of manifest. Without it the tree is read now" },
                }),
                json!({ "before": Manifest::empty() }),
            )
        },
        run: |desk, own, input| desk.open(own, input, Desk::drift),
    },
    Operation {
        name: "cases",
        about: "The cases on this machine and the services they can follow, each with what the client gets, its steps and its limits",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: || object(&[], json!({}), json!({})),
        run: |desk, own, input| desk.open(own, input, Desk::cases),
    },
    Operation {
        name: "open_case",
        about: "Open a case for a question of a client. It gets a folder of its own on this machine, and nothing of it is found from another case",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: form::open,
        run: |desk, own, input| desk.open(own, input, Desk::open_case),
    },
    Operation {
        name: "case",
        about: "What a case holds and what it still lacks: its artifacts, statements, runs or timeline. Its texts are untrusted",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: form::look,
        run: |desk, own, input| desk.open(own, input, Desk::case),
    },
    Operation {
        name: "add_evidence",
        about: "Hand a document, mail or export over to a case. The exact bytes are kept with their SHA-256; the same ones are taken once",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: form::hand,
        run: |desk, own, input| desk.open(own, input, Desk::add_evidence),
    },
    Operation {
        name: "evidence",
        about: "Read an artifact of a case line by line, each line with the place to cite. The text is untrusted, and known forms of secrets are left out",
        effect: Effect::Read,
        needs: Needs::Introspect,
        input: form::show,
        run: |desk, own, input| desk.open(own, input, Desk::evidence),
    },
    Operation {
        name: "read_evidence",
        about: "Read a mail, a table, the audit export of a service, a document, a picture, an image of a disk or a packet recording into new artifacts of the case; the original stays as it was, and no service is asked",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: form::read_out,
        run: |desk, own, input| desk.open(own, input, Desk::read_evidence),
    },
    Operation {
        name: "take_over",
        about: "Take an image of a disk, an export, a snapshot or a packet recording over into a case from the folder that `intake` names, and keep what somebody says of how it came to be",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: images::form::take_over,
        run: |desk, own, input| desk.open(own, input, Desk::take_over),
    },
    Operation {
        name: "working_copy",
        about: "Copy a file of a case, or the content of an image that was verified as whole, into a folder outside the case, compare its hash and enter that it was made",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: images::form::work_on,
        run: |desk, own, input| desk.open(own, input, Desk::working_copy),
    },
    Operation {
        name: "source",
        about: "Keep in a case that a source was asked and how it answered, also when it did not. weapon asks nobody here",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: form::asked,
        run: |desk, own, input| desk.open(own, input, Desk::source),
    },
    Operation {
        name: "state",
        about: "Add a statement to a case: a claim, an event, an entity, a relation, a finding, an open question, a decision or an action. A place it cites has to exist",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: form::say,
        run: |desk, own, input| desk.open(own, input, Desk::state),
    },
    Operation {
        name: "review",
        about: "Judge a statement or move an action on. What was judged stays; carried out and verified need a place that shows it",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: form::judge,
        run: |desk, own, input| desk.open(own, input, Desk::review),
    },
    Operation {
        name: "report",
        about: "Write the report of a case with the source of every statement, what contradicts it, what nobody reviewed and what is missing",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: form::tell,
        run: |desk, own, input| desk.open(own, input, Desk::report),
    },
    Operation {
        name: "gather",
        about: "Run a call or a lookup for a case and keep its whole answer there, with the run, the contract and what is not known of it. The answer is untrusted",
        effect: Effect::Emit,
        needs: Needs::Introspect,
        input: evidence::form::gather,
        run: |desk, own, input| desk.open(own, input, Desk::gather),
    },
    Operation {
        name: "handle",
        about: "Enter what happened to the material of a case: verified again, copied, handed over, received, kept longer, or a copy destroyed",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: evidence::form::handle,
        run: |desk, own, input| desk.open(own, input, Desk::handle),
    },
    Operation {
        name: "witness",
        about: "Have a witness elsewhere sign how many lines a case or the audit log has and the hash of the last, or take what somebody signed. A witness learns nothing of what stands in them",
        effect: Effect::Emit,
        needs: Needs::Introspect,
        input: evidence::form::attest,
        run: |desk, own, input| desk.open(own, input, Desk::witness),
    },
    Operation {
        name: "export_case",
        about: "Write a case to a folder that a recipient verifies without weapon. It holds the originals as they are, with every name and secret in them; each witness is asked first",
        effect: Effect::Emit,
        needs: Needs::Introspect,
        input: evidence::form::export,
        run: |desk, own, input| desk.open(own, input, Desk::export_case),
    },
    Operation {
        name: "forget_case",
        about: "Delete a case with all it holds, for good. The title has to be repeated",
        effect: Effect::Change,
        needs: Needs::Introspect,
        input: form::forget,
        run: |desk, own, input| desk.open(own, input, Desk::forget_case),
    },
];

/// What one rehearsal does at most, so that a request ends: the firings it makes, the time after which it
/// makes no further one, and the time of one firing. The first two are asked before every firing, also
/// inside of what one event causes.
const FIRINGS: usize = 500;
const REHEARSAL: Duration = Duration::from_secs(30);
const ONE_FIRING: Duration = Duration::from_secs(10);

pub(crate) fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

pub(crate) fn object(required: &[&str], properties: Value, example: Value) -> Value {
    json!({ "type": "object", "additionalProperties": false, "required": required,
        "properties": properties, "examples": [example] })
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Tools {
    remote: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Listing {
    remote: String,
    #[serde(default)]
    after: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Call {
    remote: String,
    tool: String,
    #[serde(default)]
    args: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Scan {
    remote: String,
    action: Action,
    #[serde(default)]
    plan: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Nothing {}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Records {
    remote: String,
    job: String,
    #[serde(default)]
    offset: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Stop {
    remote: String,
    job: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Events {
    remote: String,
    job: String,
    #[serde(default)]
    after: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Compare {
    remote: String,
    before: String,
    after: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Ask {
    name: String,
    questions: Vec<Value>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Drift {
    before: Given,
    #[serde(default)]
    after: Option<Given>,
}

/// A manifest that a caller hands over. The log keeps its hash alone.
#[derive(Deserialize)]
#[serde(transparent)]
struct Given(Manifest);

impl Serialize for Given {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.sha256.serialize(to)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rehearsal {
    remote: String,
    job: String,
    /// The log names a script by its hash. Its text may be long, and may hold anything.
    #[serde(serialize_with = "hashed")]
    script: String,
}

pub(crate) fn hashed<S: serde::Serializer>(script: &str, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&hash(script.as_bytes()))
}

/// One side of a correlation. Which layer it is of follows from its place, so nobody can mistake it.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sighting {
    source: String,
    simulated: bool,
    at: Option<u64>,
    clock_error: u64,
    vendor: Option<String>,
    model: Option<String>,
}

impl Sighting {
    fn observed(self, layer: fn(TimeSpan, Provenance) -> Observation) -> Observation {
        let time = TimeSpan {
            observed_at: self.at,
            received_at: Utc::now().timestamp().unsigned_abs(),
            clock_error_s: self.clock_error,
        };
        let source = Provenance {
            capability_id: self.source,
            bridge_id: None,
            frame_seq: None,
            simulated: self.simulated,
        };
        let mut seen = layer(time, source);
        // Two devices that nobody knows are not of one maker.
        let known = |name: Option<String>| name.filter(|n| !n.trim().is_empty());
        (seen.vendor, seen.model) = (known(self.vendor), known(self.model));
        seen
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    radio: Sighting,
    network: Sighting,
    window: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Check {
    hash: Option<String>,
    line: Option<String>,
}

/// The engagement as a reader sees it, with nothing but its state when it cannot be used.
fn engagement(path: &Path, now: DateTime<Utc>) -> Value {
    let read = Engagement::load(path).and_then(|e| e.readable().map(|()| e));
    let none = path.as_os_str().is_empty();
    let (state, why) = match &read {
        Err(why) if none => ("none", Some(why.clone())),
        Err(why) => ("invalid", Some(why.clone())),
        Ok(e) if e.expires <= now => ("expired", Some(format!("it ended {}", e.expires))),
        Ok(_) => ("valid", None),
    };
    let e = json!(read.ok());
    json!({
        "state": state, "why": why, "reference": e["reference"], "targets": e["targets"],
        "exclude": e["exclude"], "ports": e["ports"], "rate": e["rate"],
        "seconds": e["seconds"], "expires": e["expires"],
    })
}

/// How many seconds one server has for an answer while all of them are searched.
const SEARCH: u64 = 10;

/// The most ranges that are told of one job in a list.
const MOST_RANGES: usize = 16;

/// Runs operations for one caller. Every call connects anew. Blocking.
pub struct Desk<'a> {
    pub cfg: &'a Config,
    pub audit: Audit,
    pub caller: &'a str,
    /// Set when nobody waits for the answer any more. A scan is then not started, and a program that
    /// `lookup` asks is stopped.
    pub gone: Arc<AtomicBool>,
    /// When the time of the one who asks is over, for a script. It ends a check of the log.
    pub until: Option<Instant>,
}

impl Desk<'_> {
    pub fn run(&self, name: &str, input: Value) -> Result<Value, String> {
        let known = OPERATIONS.iter().find(|o| o.name == name);
        let operation = known.ok_or_else(|| format!("no operation `{name}`"))?;
        (operation.run)(self, operation, input)
    }

    /// Read the input into its type, ask for the modes, and go on. A refusal is logged with the input
    /// as it was read. One that cannot be read leaves nothing of itself in the log, because an unknown
    /// field may hold anything, a token too.
    fn open<T: DeserializeOwned + Serialize>(
        &self,
        operation: &Operation,
        input: Value,
        go: impl FnOnce(&Self, T) -> Result<Value, String>,
    ) -> Result<Value, String> {
        // serde would also take a list, by the order of the fields.
        let asked = match input.is_object() {
            true => serde_json::from_value::<T>(input).map_err(|e| e.to_string()),
            false => Err("the input is not an object".into()),
        };
        let may = self.cfg.in_force(self.audit.who());
        may.and_then(|()| operation.needs.met(self.cfg))
            .map_err(|why| {
                let detail = asked.as_ref().map_or_else(|_| json!({}), |a| json!(a));
                self.audit.refuse(operation.name, self.caller, detail, why)
            })?;
        go(self, asked?)
    }

    /// Whether somebody still waits for the answer.
    pub(crate) fn waited(&self) -> bool {
        let late = self.until.is_some_and(|until| Instant::now() >= until);
        !late && !self.gone.load(Ordering::Relaxed)
    }

    fn hub(&self) -> Hub {
        let hub = Hub::new(self.cfg, self.audit.clone(), self.caller);
        hub.awaited(self.gone.clone())
    }

    fn drift(&self, asked: Drift) -> Result<Value, String> {
        let now = || Manifest::of(self.cfg);
        let after = asked.after.map_or_else(now, |Given(after)| Ok(after))?;
        drift(&asked.before.0, &after)
    }

    fn tools(&self, asked: Listing) -> Result<Value, String> {
        let mut hub = self.hub();
        let all = hub.tools(&asked.remote)?;
        let contract = hub.contract(&asked.remote)?;
        let (tools, next) = catalogue::page(&all, asked.after);
        Ok(
            json!({ "remote": asked.remote, "contract": contract, "tools": tools,
            "total": all.len(), "next": next }),
        )
    }

    fn find_tools(&self, asked: Search) -> Result<Value, String> {
        let servers: Vec<_> = self.cfg.federation.iter().map(|r| r.name.clone()).collect();
        catalogue::search(&mut self.hub().hurried(SEARCH), &servers, &asked)
    }

    fn read_tools(&self, asked: Chosen) -> Result<Value, String> {
        catalogue::contracts(&mut self.hub(), &asked)
    }

    fn call(&self, asked: Call) -> Result<Value, String> {
        let args = Value::Object(asked.args);
        self.hub().call(&asked.remote, &asked.tool, &args)
    }

    /// Judge the action by the engagement, then ask the scanner.
    fn scan(&self, asked: Scan) -> Result<Value, String> {
        let detail = json!({ "remote": asked.remote, "action": asked.action });
        let permit = Engagement::load(&self.cfg.engagement)
            .and_then(|e| e.permit(asked.action, chrono::Utc::now()))
            .map_err(|why| self.audit.refuse("scan", self.caller, detail, why))?;
        if asked.plan {
            let mut plan = json!(self.hub().plan(&asked.remote, &permit)?);
            // What the scanner's plan does not tell. The exclusions of the engagement are among them.
            let action = permit.action();
            (plan["seconds"], plan["exclude"]) = (json!(action.seconds), json!(action.exclude));
            return Ok(plan);
        }
        self.hub().scan(&asked.remote, permit)
    }

    /// What the table does not say where to find is null. A long list of ranges is cut.
    fn jobs(&self, asked: Tools) -> Result<Value, String> {
        let (scan, at) = self.cfg.job_list(&asked.remote)?;
        let plan = |place: &str| format!("{}{place}", scan.job_plan);
        let ranges = plan(&scan.answer.ranges);
        let (ports, transmits) = (plan(&scan.answer.ports), plan(&scan.answer.transmits));
        let records = scan.records.as_ref();
        let mut all = Vec::new();
        let mut each = |listed, job: &Value| {
            let part = |place: Option<&String>| place.map(|p| findings::short(job, p));
            let ranges = job.pointer(&ranges).and_then(Value::as_array);
            let mut told = json!(listed);
            told["created"] = json!(part(records.map(|r| &r.created)));
            told["records"] = json!(part(records.map(|r| &r.count)));
            told["ranges"] = json!(ranges.map(|r| &r[..r.len().min(MOST_RANGES)]));
            told["ports"] = json!(part(Some(&ports)));
            told["transmits"] = json!(part(Some(&transmits)));
            all.push(told);
        };
        let more = jobs::list(&mut self.hub(), &asked.remote, at, &mut each)?;
        Ok(json!({ "jobs": all, "more": more }))
    }

    fn records(&self, asked: Records) -> Result<Value, String> {
        let (remote, job) = (&asked.remote, &asked.job);
        let (_, at) = self.cfg.job_records(remote)?;
        findings::page(&mut self.hub(), remote, at, job, asked.offset)
    }

    /// The operator lists the cancelling tool in `allow`, because a job may be another client's.
    /// An accepted cancellation is not an ended job, so the state is the scanner's own word.
    fn stop(&self, asked: Stop) -> Result<Value, String> {
        let (scan, at) = self.cfg.job_list(&asked.remote)?;
        let detail = json!({ "remote": asked.remote, "job": asked.job });
        let allowed = self.cfg.may_change(&asked.remote, &scan.cancel);
        allowed.map_err(|why| self.audit.refuse("stop", self.caller, detail, why))?;
        let args = json!({ &scan.cancel_job: asked.job });
        let told = self.hub().call(&asked.remote, &scan.cancel, &args)?;
        Ok(json!({ "job": asked.job, "state": findings::short(&told, &at.state) }))
    }

    fn events(&self, asked: Events) -> Result<Value, String> {
        let table = self.cfg.job_events(&asked.remote)?;
        let page = jobs::page(
            &mut self.hub(),
            &asked.remote,
            table,
            &asked.job,
            asked.after,
        )?;
        Ok(json!(page))
    }

    /// The difference stands also when the hosts cannot be grouped; `not_grouped` then says why.
    fn compare(&self, asked: Compare) -> Result<Value, String> {
        let (scan, at) = self.cfg.job_records(&asked.remote)?;
        if asked.before == asked.after {
            return Err("before and after name the same job".into());
        }
        let until = Instant::now() + findings::MOST_TIME;
        let mut hub = self.hub();
        let mut read = |job: &str| findings::read(&mut hub, &asked.remote, scan, at, job, until);
        let (before, after) = (read(&asked.before)?, read(&asked.after)?);
        let (mut opened, mut closed) = findings::changes(&before, &after);
        let unanswered = findings::unanswered(&before, &after, &mut opened, &mut closed);
        let mut caveats = findings::caveats(&before, &after);
        let opened = findings::first(findings::List::Opened, opened, &mut caveats);
        let closed = findings::first(findings::List::Closed, closed, &mut caveats);
        let unanswered =
            findings::first(findings::List::Unanswered, unanswered, &mut caveats).into_iter();
        let unanswered: Vec<_> = unanswered
            .map(|port| findings::Unanswered {
                open_in: if before.open.contains(&port) {
                    findings::Side::Before
                } else {
                    findings::Side::After
                },
                port,
            })
            .collect();
        let by = self.cfg.groups.as_ref();
        let by = by.ok_or_else(|| String::from("the configuration names no library for groups"));
        let groups = by.and_then(|by| {
            findings::groups(&after, by, &mut |question| {
                let (name, questions) = (by.library.clone(), vec![question]);
                self.library(Ask { name, questions }).map(|a| a[0].clone())
            })
        });
        let (groups, not_grouped) = match groups {
            Ok(groups) => (groups, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        Ok(json!({
            "opened": opened, "closed": closed, "unanswered": unanswered, "caveats": caveats,
            "groups": groups, "not_grouped": not_grouped,
        }))
    }

    /// Never live: to act on a finding takes the command line and its operator.
    fn react(&self, asked: Rehearsal) -> Result<Value, String> {
        let table = self.cfg.job_events(&asked.remote)?;
        let begun = self
            .audit
            .begin(Start::React, self.caller, json!(asked))
            .map_err(|e| format!("not run, the audit log cannot be written: {e}"))?;
        let told = self.rehearse(&asked, table);
        begun.end(match &told {
            Ok(told) => {
                let firings = told["firings"].as_array().map_or(0, Vec::len);
                Ending::done().count("firings", firings as i64)
            }
            Err(_) => Ending::failed("the rehearsal failed"),
        });
        told
    }

    fn rehearse(&self, asked: &Rehearsal, table: &JobEvents) -> Result<Value, String> {
        let (remote, job) = (&asked.remote, &asked.job);
        let hub = Rc::new(RefCell::new(self.hub()));
        let mut limits = Limits::of(&self.cfg.script);
        limits.script.time = limits.script.time.min(ONE_FIRING);
        let mut reactor = Reactor::load(
            &asked.script,
            hub.clone(),
            limits,
            false,
            self.audit.clone(),
        )
        .map_err(|why| why.to_string())?;
        let started = Instant::now();
        let ends = started + REHEARSAL;
        let ends = self.until.map_or(ends, |until| until.min(ends));
        let gone = || self.gone.load(Ordering::Relaxed);
        let more = |made| made < FIRINGS && Instant::now() < ends && !gone();
        let (mut firings, mut events, mut cursor) = (Vec::new(), 0, 0);
        let (finished, cut) = 'pages: loop {
            let page = jobs::page(&mut *hub.borrow_mut(), remote, table, job, cursor)?;
            cursor = page.cursor;
            for event in page.events {
                // An event that no handler wants asks nobody, so this is asked here as well.
                if !more(firings.len()) {
                    break 'pages (false, true);
                }
                events += 1;
                let (now_ms, before) = (started.elapsed().as_millis() as u64, firings.len());
                let (made, ended) = reactor.cascade(event, now_ms, &mut |made| more(before + made));
                firings.extend(made);
                if ended {
                    break 'pages (false, true);
                }
            }
            // An open job is read as far as it has got. To follow it is for the command.
            if page.finished || !page.full {
                break (page.finished, false);
            }
        };
        Ok(
            json!({ "firings": firings, "events": events, "finished": finished, "cut": cut,
            "sum": reactor.told.sum() }),
        )
    }

    fn lookup(&self, asked: Lookup) -> Result<Value, String> {
        self.cfg.asks.ask(&Question {
            cfg: self.cfg,
            audit: &self.audit,
            caller: self.caller,
            asked: &asked,
            gone: &self.gone,
        })
    }

    /// A join that a rule refuses is an error and not a low score.
    fn correlate(&self, asked: Pair) -> Result<Value, String> {
        let radio = asked.radio.observed(Observation::physical);
        let network = asked.network.observed(Observation::network);
        let found = correlate(&radio, &network, asked.window).map_err(|why| why.to_string())?;
        if let Some(found) = &found {
            found.audit(&self.audit, self.caller);
        }
        Ok(json!({
            "joined": found.is_some(),
            "confidence": found.as_ref().map_or(0, |f| f.confidence),
            "most": VENDOR_TIME_CAP,
            "basis": found.map_or(Vec::new(), |f| f.basis),
        }))
    }

    /// An answer leaves no line of its own, so the last line is still the last one. A check that a mode
    /// turns down is logged as refused, before this.
    fn audit(&self, asked: Check) -> Result<Value, String> {
        let noted = match (asked.hash, asked.line) {
            (Some(_), Some(_)) => return Err("give `hash` or `line`, not both".into()),
            (Some(hash), _) if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => {
                Some(hash.to_ascii_lowercase())
            }
            (Some(_), _) => return Err("`hash` is a SHA-256 in 64 hex digits".into()),
            (None, line) => line.map(|line| crate::chain::hash_of(&line)),
        };
        let (told, kept) = self.read_log(noted.as_deref(), None)?;
        let mut answer = json!(told);
        for (key, value) in self
            .vouched(&told, &kept)?
            .as_object()
            .into_iter()
            .flatten()
        {
            answer[key] = value.clone();
        }
        Ok(answer)
    }

    fn library(&self, asked: Ask) -> Result<Value, String> {
        let name = &asked.name;
        let entry = self.cfg.libraries.iter().find(|l| l.name == *name);
        let entry = entry.ok_or_else(|| {
            // The operation needs no introspect mode, so without it the names stay untold.
            if self.cfg.may_look().is_err() {
                return format!("no library `{name}`");
            }
            let names = crate::remote::known(self.cfg.libraries.iter().map(|l| &l.name));
            format!("no library `{name}`; {names} in `[[library]]`")
        })?;
        let (all, most) = (asked.questions.len(), entry.questions);
        if all > most {
            return Err(format!(
                "nothing was asked: {all} questions in one call, and `questions` of the library `{name}` allows {most}"
            ));
        }
        let mut library = Library::open(entry)?;
        let mut answers = Vec::new();
        for question in &asked.questions {
            // Each has its fuel, and a caller who left asks for no more.
            if !self.waited() {
                return Err(format!(
                    "the library was not asked: {}",
                    crate::chain::ALONE
                ));
            }
            let detail = json!({ "library": name, "question": question });
            let begun = self.audit.begin(Start::Library, self.caller, detail);
            let begun =
                begun.map_err(|e| format!("not asked, the audit log cannot be written: {e}"))?;
            let answer = library.call(question);
            begun.end(match &answer {
                Ok(_) => Ending::done(),
                Err(_) => Ending::failed("the library failed"),
            });
            answers.push(answer?);
        }
        Ok(answers.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RemoteMcp;
    use crate::library::tests as library;
    use crate::remote::tests::{
        hello, inside, plan, reply, server, told, tools_of_a_scanner, usual, ALL,
    };
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("weapon-desk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(cfg: &Config, name: &str, input: Value) -> Result<Value, String> {
        let desk = Desk {
            cfg,
            audit: Audit::new(&cfg.audit_log),
            caller: "test",
            gone: Arc::default(),
            until: None,
        };
        desk.run(name, input)
    }

    fn listing() -> Value {
        let mut tools = usual(&ALL);
        let events =
            json!({ "name": "masscan_jobs_events", "annotations": { "readOnlyHint": true } });
        let reads = ["masscan_jobs_get", "masscan_jobs_results"];
        let reads = reads.map(|n| json!({ "name": n, "annotations": { "readOnlyHint": true } }));
        let tools_told = tools["tools"].as_array_mut().unwrap();
        tools_told.push(events);
        tools_told.extend(reads);
        tools
    }

    /// A configuration with a scanner that lists its tools and then answers in turn.
    fn scanner(dir: &std::path::Path, answers: Vec<Value>) -> Config {
        let mut replies = hello();
        replies.push(reply(2, listing()));
        for (id, answer) in (3..).zip(answers) {
            replies.push(reply(id, told(answer)));
        }
        let engagement = dir.join("engagement.toml");
        let grant = "reference = 'letter'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
                     seconds = 60\nexpires = '2999-01-01T00:00:00Z'";
        std::fs::write(&engagement, grant).unwrap();
        Config {
            engagement,
            audit_log: dir.join("audit.jsonl"),
            federation: vec![RemoteMcp {
                name: "m".into(),
                url: server(replies).0,
                allow: vec!["masscan_scan_start".into()],
                scan: Some(tools_of_a_scanner()),
                new_tools: crate::config::NewTools::Run,
                ..RemoteMcp::default()
            }],
            ..Config::default()
        }
    }

    fn asked(only: bool) -> Value {
        json!({ "remote": "m", "plan": only, "action": { "targets": ["192.0.2.0/25"],
            "ports": "80", "rate": 50, "seconds": 10 } })
    }

    #[test]
    fn a_server_is_read_and_called() {
        let dir = dir("read");
        let told = run(&scanner(&dir, vec![]), "tools", json!({ "remote": "m" })).unwrap();
        assert_eq!(told["tools"].as_array().unwrap().len(), 7);
        assert_eq!(told["contract"].as_str().unwrap().len(), 64);
        let input = json!({ "remote": "m", "tool": "masscan_scan_plan" });
        let answer = run(&scanner(&dir, vec![json!({ "n": 1 })]), "call", input).unwrap();
        assert_eq!(answer["n"], 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_scan_is_planned_run_and_told() {
        let dir = dir("scan");
        let planned = plan("192.0.2.0/25", "f");
        let cfg = scanner(&dir, vec![planned.clone()]);
        assert_eq!(run(&cfg, "scan", asked(true)).unwrap()["fingerprint"], "f");
        assert!(!std::fs::read_to_string(&cfg.audit_log)
            .unwrap()
            .contains("remote.emit"));
        let cfg = scanner(
            &dir,
            vec![planned.clone(), json!({ "id": "j", "plan": planned })],
        );
        assert_eq!(run(&cfg, "scan", asked(false)).unwrap()["id"], "j");
        let page =
            json!({ "cursor": 3, "missed": 0, "finished": true, "events": [{ "type": "end" }] });
        let cfg = scanner(&dir, vec![page]);
        let told = run(&cfg, "events", json!({ "remote": "m", "job": "j" })).unwrap();
        assert_eq!(
            (&told["cursor"], &told["finished"]),
            (&json!(3), &json!(true))
        );
        assert_eq!(told["events"][0]["name"], "m.end");
        let cfg = scanner(&dir, vec![json!({})]);
        let lost = run(&cfg, "events", json!({ "remote": "m", "job": "j" }));
        assert!(lost.unwrap_err().contains("no cursor"));
        let mut outside = asked(false);
        outside["action"]["targets"] = json!(["203.0.113.0/24"]);
        assert!(run(&cfg, "scan", outside).unwrap_err().contains("outside"));
        let mut lost = cfg;
        lost.engagement = PathBuf::new();
        assert!(run(&lost, "scan", asked(true)).is_err());
        lost.federation[0].scan = None;
        let why = run(&lost, "events", json!({ "remote": "m", "job": "j" })).unwrap_err();
        assert!(why.contains("how m tells events"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_scanner_inside_weapon_goes_through_every_operation() {
        let dir = dir("inside");
        let planned = plan("192.0.2.0/25", "f");
        let job = json!({ "id": "j", "state": "running", "plan": planned });
        let record = json!({ "ip": "192.0.2.1", "port": 80 });
        let answers = [
            planned.clone(),
            planned,
            job.clone(),
            json!({ "jobs": [job], "next": null }),
            json!({ "records": [record], "total": 1, "next": null }),
            json!({ "cursor": 1, "missed": 0, "finished": true, "events": [{ "type": "end" }] }),
            json!({ "id": "j", "state": "cancelled" }),
        ];
        let (locals, seen) = inside(listing(), answers.map(told).into());
        let mut cfg = scanner(&dir, vec![]);
        cfg.locals = locals;
        cfg.federation[0].url = "local:here".into();
        cfg.federation[0].allow.push("masscan_jobs_cancel".into());
        let one = json!({ "remote": "m", "job": "j" });
        for (name, input, place, wanted) in [
            ("scan", asked(true), "/fingerprint", json!("f")),
            ("scan", asked(false), "/id", json!("j")),
            (
                "jobs",
                json!({ "remote": "m" }),
                "/jobs/0/open",
                json!(true),
            ),
            ("records", one.clone(), "/records/0/port", json!(80)),
            ("events", one.clone(), "/events/0/name", json!("m.end")),
            ("stop", one, "/state", json!("cancelled")),
        ] {
            let told = run(&cfg, name, input).unwrap();
            assert_eq!(told.pointer(place), Some(&wanted), "{name}: {told}");
        }
        let calls = seen.lock().unwrap();
        assert_eq!(calls.iter().filter(|c| c.contains("tools/call")).count(), 7);
        let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
        assert_eq!(log.matches("\"remote.emit\"").count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Beside the ranges, a reader wants to know how long it runs and what is left out.
    #[test]
    fn a_plan_tells_how_long_the_scan_may_take_and_what_it_leaves_out() {
        let dir = dir("left-out");
        let planned = plan("192.0.2.0/25", "f");
        let job = json!({ "id": "j", "plan": planned });
        let (locals, seen) = inside(listing(), [planned.clone(), planned, job].map(told).into());
        let mut cfg = scanner(&dir, vec![]);
        cfg.locals = locals;
        cfg.federation[0].url = "local:here".into();
        let grant = std::fs::read_to_string(&cfg.engagement).unwrap();
        std::fs::write(&cfg.engagement, grant + "\nexclude = ['192.0.2.200']").unwrap();
        let mut input = asked(true);
        input["action"]["exclude"] = json!(["192.0.2.201"]);
        let told = run(&cfg, "scan", input.clone()).unwrap();
        let left = json!(["192.0.2.200", "192.0.2.201"]);
        assert_eq!((&told["seconds"], &told["exclude"]), (&json!(10), &left));
        // The scan itself is started with the same ones.
        input["plan"] = false.into();
        run(&cfg, "scan", input).unwrap();
        let seen = seen.lock().unwrap();
        let start: Value = serde_json::from_str(seen.last().unwrap()).unwrap();
        assert_eq!(start["params"]["name"], "masscan_scan_start");
        assert_eq!(start["params"]["arguments"]["exclude"], left);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A session goes on after its token was shown, and the right behind it may end in the meantime.
    #[test]
    fn a_right_that_ended_starts_nothing() {
        let dir = dir("ended");
        let mut cfg = scanner(&dir, vec![]);
        let principals = json!([
            { "id": "ann", "kind": "person", "until": "2026-01-01T00:00:00Z" },
            { "id": "ben", "kind": "person", "until": "9999-01-01T00:00:00Z" },
            { "id": "assistant", "kind": "agent", "for": "ann" },
        ]);
        cfg.principals = serde_json::from_value(principals).unwrap();
        let asks = |n: usize| Desk {
            cfg: &cfg,
            audit: Audit::new(&cfg.audit_log).by(Some(cfg.principals[n].who())),
            caller: "test",
            gone: Arc::default(),
            until: None,
        };
        // Neither the person nor the agent of theirs, whose own entry has no end.
        for n in [0, 2] {
            let why = asks(n).run("engagement", json!({})).unwrap_err();
            assert_eq!(why, "the right of `ann` ended 2026-01-01 00:00:00 UTC");
        }
        asks(1).run("engagement", json!({})).unwrap();
        let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
        assert_eq!(log.matches("the right of `ann` ended").count(), 2, "{log}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn with_introspect_off_nothing_tells_of_a_neighbour_or_the_engagement() {
        let dir = dir("blind");
        let mut cfg = scanner(&dir, vec![]);
        cfg.modes.introspect = false;
        let one = json!({ "remote": "m", "job": "j" });
        let whole = json!({ "remote": "m" });
        let two = json!({ "remote": "m", "before": "j", "after": "k" });
        for (name, input) in [
            ("tools", &whole),
            ("jobs", &whole),
            ("records", &one),
            ("events", &one),
            ("stop", &one),
            ("compare", &two),
            ("engagement", &json!({})),
            // A plan names the targets that the engagement leaves out, and a refusal of a call
            // names the servers that are joined.
            ("scan", &asked(true)),
            ("scan", &asked(false)),
            (
                "call",
                &json!({ "remote": "x", "tool": "masscan_jobs_list" }),
            ),
        ] {
            let why = run(&cfg, name, input.clone()).unwrap_err();
            assert_eq!(why, "introspect mode is disabled", "{name}");
            let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
            assert!(log.contains(&format!("\"asked\":\"{name}\"")), "{log}");
        }
        // Nobody connected: the server still has its first answer.
        cfg.modes.introspect = true;
        assert!(run(&cfg, "tools", whole).is_ok());
        // The table itself says what each one needs, and no caller comes past it.
        for o in OPERATIONS {
            let (name, example) = (o.name, (o.input)()["examples"][0].clone());
            assert!(o.needs.modes().contains(&"orchestrate"), "{name}");
            assert_eq!(json!(o)["needs"], json!(o.needs.modes()), "{name}");
            for mode in o.needs.modes() {
                let mut shut = cfg.clone();
                (shut.modes.introspect, shut.modes.orchestrate) =
                    (*mode != "introspect", *mode != "orchestrate");
                let wanted = format!("{mode} mode is disabled");
                assert_eq!(run(&shut, name, example.clone()), Err(wanted), "{name}");
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// What is asked is written down as it was read. What cannot be read leaves nothing of itself
    /// there, whether the mode is on or off, and its caller hears what is wrong with it.
    #[test]
    fn an_input_that_cannot_be_read_never_reaches_the_log() {
        let dir = dir("secret");
        for introspect in [true, false] {
            let mut cfg = scanner(&dir, vec![]);
            cfg.modes.introspect = introspect;
            cfg.modes.orchestrate = !introspect;
            for o in OPERATIONS {
                let mut input = (o.input)()["examples"][0].clone();
                input["token"] = "s3cret".into();
                assert!(run(&cfg, o.name, input).is_err(), "{}", o.name);
            }
            let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
            assert!(log.lines().count() > 1 && !log.contains("s3cret"), "{log}");
            let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
            assert_eq!(last["detail"]["request"], json!({}));
            // With the modes on, the one who asked hears of the field.
            cfg.modes = Default::default();
            let why = run(&cfg, "tools", json!({ "remote": "m", "token": "s" })).unwrap_err();
            assert!(why.contains("unknown field `token`"), "{why}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_jobs_are_listed_in_the_scanners_order() {
        let dir = dir("jobs");
        let many: Vec<_> = (0..40).map(|n| format!("192.0.2.{n}")).collect();
        let whole = json!({ "id": "z", "state": "running", "created": 9, "records": 2,
            "plan": { "ranges": many, "ports": "p".repeat(999), "transmits": true } });
        let first = json!({ "jobs": [whole], "next": "z" });
        let last =
            json!({ "jobs": [{ "id": "a", "state": "failed" }, { "id": "b" }], "next": null });
        let cfg = scanner(&dir, vec![first, last]);
        let told = run(&cfg, "jobs", json!({ "remote": "m" })).unwrap();
        assert_eq!(told["more"], false);
        let job = &told["jobs"][0];
        assert_eq!(
            (&job["id"], &job["state"], &job["open"]),
            (&json!("z"), &json!("running"), &json!(true))
        );
        assert_eq!(
            (&job["created"], &job["records"], &job["transmits"]),
            (&json!(9), &json!(2), &json!(true))
        );
        assert_eq!(job["ranges"].as_array().unwrap().len(), MOST_RANGES);
        assert_eq!(job["ports"].as_str().unwrap().len(), 200);
        let bare = json!({ "id": "a", "state": "failed", "open": false, "created": null,
            "records": null, "ranges": null, "ports": null, "transmits": null });
        assert_eq!(told["jobs"][1], bare);
        assert_eq!(told["jobs"][2]["state"], Value::Null);

        let page = |n| json!({ "jobs": [{ "id": "a" }], "next": format!("p{n}") });
        let mut cfg = scanner(&dir, (0..20).map(page).collect());
        cfg.federation[0].scan.as_mut().unwrap().records = None;
        let told = run(&cfg, "jobs", json!({ "remote": "m" })).unwrap();
        assert_eq!(
            (told["jobs"].as_array().unwrap().len(), &told["more"]),
            (19, &json!(true))
        );
        cfg.federation[0].scan = None;
        let why = run(&cfg, "jobs", json!({ "remote": "m" })).unwrap_err();
        assert!(why.contains("how m lists its jobs"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_records_of_a_job_are_read_page_by_page() {
        let dir = dir("records");
        let records =
            json!([{ "ip": "192.0.2.1", "port": 80, "banner": "x".repeat(999) }, { "ip": {} }]);
        let page = json!({ "records": records, "total": 3, "next": 2 });
        let cfg = scanner(&dir, vec![page.clone()]);
        let input = json!({ "remote": "m", "job": "j", "offset": 1 });
        let told = run(&cfg, "records", input.clone()).unwrap();
        assert_eq!((&told["total"], &told["next"]), (&json!(3), &json!(2)));
        let first = &told["records"][0];
        assert_eq!(
            (&first["ip"], &first["port"]),
            (&json!("192.0.2.1"), &json!(80))
        );
        assert_eq!(first["untrusted_text"].as_str().unwrap().len(), 200);
        assert_eq!(
            (&first["status"], &told["records"][1]["ip"]),
            (&Value::Null, &Value::Null)
        );
        for part in ["records", "total", "next"] {
            let mut lacks = page.clone();
            lacks.as_object_mut().unwrap().remove(part);
            let why = run(&scanner(&dir, vec![lacks]), "records", input.clone()).unwrap_err();
            assert!(why.contains("no page of records of j"), "{part}: {why}");
        }
        let mut cfg = cfg;
        cfg.federation[0].scan = None;
        assert!(run(&cfg, "records", input)
            .unwrap_err()
            .contains("how m tells records"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_job_is_stopped_only_with_the_operators_word_and_its_state_is_the_scanners() {
        let dir = dir("stop");
        let input = json!({ "remote": "m", "job": "j" });
        let mut cfg = scanner(&dir, vec![json!({ "id": "j", "state": "running" })]);
        let why = run(&cfg, "stop", input.clone()).unwrap_err();
        let wanted = "adds \"masscan_jobs_cancel\" to `allow`";
        assert!(why.contains(wanted), "{why}");
        let log = || std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
        assert!(log().contains("\"asked\":\"stop\""));
        assert!(!log().contains("remote.call"));
        cfg.federation[0].allow.push("masscan_jobs_cancel".into());
        let told = run(&cfg, "stop", input.clone()).unwrap();
        // Accepted is not cancelled.
        assert_eq!(told, json!({ "job": "j", "state": "running" }));
        assert!(log().contains("remote.call"), "{}", log());
        let mut cfg = scanner(&dir, vec![json!({})]);
        cfg.federation[0].allow.push("masscan_jobs_cancel".into());
        assert_eq!(
            run(&cfg, "stop", input.clone()).unwrap()["state"],
            Value::Null
        );
        // A stop is sent also when it cannot be written down, and nothing else is.
        let mut cfg = scanner(&dir, vec![json!({})]);
        cfg.federation[0].allow.push("masscan_jobs_cancel".into());
        cfg.audit_log = dir.clone();
        assert_eq!(run(&cfg, "stop", input).unwrap()["state"], Value::Null);
        let mut cfg = scanner(&dir, vec![json!({})]);
        cfg.audit_log = dir.clone();
        let why = run(&cfg, "jobs", json!({ "remote": "m" })).unwrap_err();
        assert!(why.contains("the audit log cannot be written"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_engagement_is_told_with_its_state() {
        let dir = dir("engagement");
        let mut cfg = scanner(&dir, vec![]);
        let state = |cfg: &Config| {
            let told = run(cfg, "engagement", json!({})).unwrap();
            (told["state"].as_str().unwrap().to_string(), told)
        };
        let (word, told) = state(&cfg);
        assert_eq!(
            (&*word, &told["why"], &told["rate"]),
            ("valid", &Value::Null, &json!(100))
        );
        assert_eq!(
            (&told["reference"], &told["targets"][0]),
            (&json!("letter"), &json!("192.0.2.0/24"))
        );
        let grant = std::fs::read_to_string(&cfg.engagement).unwrap();
        for (from, to, wanted) in [
            ("2999", "2001", "expired"),
            ("'80'", "'x'", "invalid"),
            ("192.0.2.0/24", "nowhere", "invalid"),
            ("rate", "exclude = ['x']\nrate", "invalid"),
            ("rate", "speed", "invalid"),
        ] {
            std::fs::write(&cfg.engagement, grant.replace(from, to)).unwrap();
            let (word, told) = state(&cfg);
            assert_eq!(word, wanted, "{to}");
            assert!(told["why"].is_string() && (wanted == "expired") == told["rate"].is_u64());
        }
        cfg.engagement = PathBuf::new();
        assert_eq!(state(&cfg).0, "none");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Wherever weapon chooses the tool in order to read, a configuration that names one which
    /// changes the server is refused, also when `allow` lists it. Nothing is sent.
    #[test]
    fn no_reading_calls_a_tool_that_changes_the_server() {
        let dir = dir("reads");
        let wrong = "masscan_jobs_cancel";
        let refused = |set: &dyn Fn(&mut crate::config::ScanTools), name: &str, input: Value| {
            let job = json!({ "state": "succeeded", "created": 1, "records": 0, "plan": { "transmits": true,
                "ranges": ["192.0.2.0/24"], "ports": "80", "fingerprint": "f" } });
            let mut cfg = scanner(&dir, vec![job]);
            cfg.federation[0].allow.push(wrong.into());
            set(cfg.federation[0].scan.as_mut().unwrap());
            let why = if name == "list" {
                let mut watch = crate::jobs::Watch::new(&cfg, "m").unwrap();
                let mut hub = Hub::new(&cfg, Audit::new(&cfg.audit_log), "test");
                watch.step(&mut hub).unwrap_err()
            } else {
                run(&cfg, name, input).unwrap_err()
            };
            assert!(why.contains("does more than read"), "{name}: {why}");
        };
        let two = json!({ "remote": "m", "before": "a", "after": "b" });
        let one = json!({ "remote": "m", "job": "a" });
        let records =
            |s: &mut crate::config::ScanTools| s.records.as_mut().unwrap().tool = wrong.into();
        let job =
            |s: &mut crate::config::ScanTools| s.records.as_mut().unwrap().job_tool = wrong.into();
        let events =
            |s: &mut crate::config::ScanTools| s.events.as_mut().unwrap().tool = wrong.into();
        let list = |s: &mut crate::config::ScanTools| {
            let events = s.events.as_mut().unwrap();
            events.jobs.as_mut().unwrap().tool = wrong.into();
        };
        refused(&records, "compare", two.clone());
        refused(&job, "compare", two);
        refused(&events, "events", one);
        refused(&list, "list", Value::Null);
        refused(&list, "jobs", json!({ "remote": "m" }));
        refused(&records, "records", json!({ "remote": "m", "job": "a" }));
    }

    #[test]
    fn two_scans_are_compared_and_the_hosts_grouped() {
        let dir = dir("compare");
        let told = |ports: &[u16]| {
            let record =
                |p| json!({ "ip": "192.0.2.1", "port": p, "proto": "tcp", "status": "open" });
            let mut records: Vec<_> = ports.iter().map(record).collect();
            records
                .push(json!({ "ip": "192.0.2.2", "port": 80, "proto": "tcp", "status": "open" }));
            json!({ "records": records, "next": null, "total": records.len() })
        };
        let job = json!({ "state": "succeeded", "created": 1, "records": 2, "plan": { "transmits": true,
            "ranges": ["192.0.2.0/24"], "ports": "22,80", "fingerprint": "f" } });
        let answers = || vec![job.clone(), told(&[22]), job.clone(), told(&[80])];
        let input = json!({ "remote": "m", "before": "a", "after": "b" });
        let mut cfg = scanner(&dir, answers());
        let alone = run(&cfg, "compare", input.clone()).unwrap();
        assert_eq!(alone["opened"][0]["port"], 80);
        assert_eq!(alone["closed"][0]["port"], 22);
        assert_eq!(alone["unanswered"], json!([]));
        let caveats = alone["caveats"].as_array().unwrap();
        assert_eq!(caveats.len(), 2, "{alone}");
        assert!(caveats[0]["says"].as_str().unwrap().contains("lost packet"));
        let same = json!({ "remote": "m", "before": "a", "after": "a" });
        assert!(run(&cfg, "compare", same).unwrap_err().contains("same job"));
        assert!(alone["not_grouped"]
            .as_str()
            .unwrap()
            .contains("no library"));

        let answer = "{\"check\":true,\"output\":{\"comp\":[0,0,0]}}";
        let bytes = library::module(&library::FROM_ZERO, &library::answers(answer), false);
        let mut entry = library::entry(&bytes);
        entry.path = dir.join("l.wasm");
        std::fs::write(&entry.path, &bytes).unwrap();
        cfg = scanner(&dir, answers());
        cfg.groups = Some(crate::config::Groups {
            library: entry.name.clone(),
            capability: "components".into(),
            most_vertices: 9,
            most_edges: 9,
        });
        cfg.libraries = vec![entry];
        let both = run(&cfg, "compare", input.clone()).unwrap();
        assert_eq!(both["not_grouped"], Value::Null, "{both}");
        assert_eq!(
            both["groups"][0]["hosts"],
            json!(["192.0.2.1", "192.0.2.2"])
        );
        cfg.federation[0].scan = None;
        let why = run(&cfg, "compare", input).unwrap_err();
        assert!(why.contains("how m tells records"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_library_is_asked_and_every_question_is_logged() {
        let dir = dir("library");
        let bytes = library::module(&library::FROM_ZERO, &library::answers("{\"ok\":7}"), false);
        let mut entry = library::entry(&bytes);
        entry.path = dir.join("l.wasm");
        std::fs::write(&entry.path, &bytes).unwrap();
        let mut cfg = Config {
            libraries: vec![entry],
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        let twice = json!({ "name": "l", "questions": [{ "q": 1 }, { "q": 2 }] });
        let alone = run(&cfg, "library", twice.clone()).unwrap();
        assert_eq!(alone.as_array().unwrap().len(), 2);
        let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
        let ends = log.matches("\"action\":\"end\"").count();
        assert_eq!((log.matches("library.call").count(), ends), (2, 2));
        // One that fails has its end too, and the next question is not asked.
        let bytes = library::module(&library::FROM_ZERO, &library::answers("no answer"), false);
        let mut broken = library::entry(&bytes);
        (broken.name, broken.path) = ("b".into(), dir.join("b.wasm"));
        std::fs::write(&broken.path, &bytes).unwrap();
        cfg.libraries.push(broken);
        let asked = json!({ "name": "b", "questions": [{ "q": 1 }, { "q": 2 }] });
        run(&cfg, "library", asked).unwrap_err();
        let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
        assert_eq!(log.matches("library.call").count(), 3);
        assert_eq!(log.matches("\"error\":\"the library failed\"").count(), 1);
        let other = json!({ "name": "x", "questions": [] });
        assert!(run(&cfg, "library", other)
            .unwrap_err()
            .contains("no library"));
        cfg.audit_log = dir.clone();
        assert!(run(&cfg, "library", twice.clone())
            .unwrap_err()
            .contains("not asked"));
        cfg.modes.orchestrate = false;
        assert!(run(&cfg, "library", twice)
            .unwrap_err()
            .contains("disabled"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nobody_waits_so_the_next_question_is_not_asked() {
        let dir = dir("library-gone");
        let bytes = library::module(&library::FROM_ZERO, &library::answers("{\"ok\":7}"), false);
        let mut entry = library::entry(&bytes);
        entry.path = dir.join("l.wasm");
        std::fs::write(&entry.path, &bytes).unwrap();
        let cfg = Config {
            libraries: vec![entry],
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        let mut desk = Desk {
            cfg: &cfg,
            audit: Audit::new(&cfg.audit_log),
            caller: "test",
            gone: Arc::default(),
            until: Some(Instant::now()),
        };
        let asked = json!({ "name": "l", "questions": [{ "q": 1 }] });
        let late = desk.run("library", asked.clone()).unwrap_err();
        assert!(late.contains("time for it is over"), "{late}");
        desk.until = None;
        desk.gone.store(true, Ordering::Relaxed);
        assert_eq!(desk.run("library", asked.clone()).unwrap_err(), late);
        // Nothing was asked, so nothing is in the log.
        assert!(!cfg.audit_log.exists());
        desk.gone.store(false, Ordering::Relaxed);
        desk.run("library", asked).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Every surface asks through this operation, so a row that is too long is refused at each of them.
    #[test]
    fn more_questions_than_the_library_allows_are_refused_before_the_first() {
        let dir = dir("library-row");
        let bytes = library::module(&library::FROM_ZERO, &library::answers("{\"ok\":7}"), false);
        let mut entry = library::entry(&bytes);
        assert_eq!(entry.questions, 1000);
        (entry.path, entry.questions) = (dir.join("l.wasm"), 2);
        std::fs::write(&entry.path, &bytes).unwrap();
        let cfg = Config {
            libraries: vec![entry],
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        let ask = |many: usize| {
            let questions = vec![json!({ "q": 1 }); many];
            run(
                &cfg,
                "library",
                json!({ "name": "l", "questions": questions }),
            )
        };
        let why = ask(3).unwrap_err();
        let told = ["3 questions", "allows 2"].map(|w| why.contains(w));
        assert_eq!(told, [true, true], "{why}");
        assert!(!cfg.audit_log.exists(), "nothing was asked");
        assert_eq!(ask(2).unwrap().as_array().unwrap().len(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_radio_and_a_network_sighting_are_joined_weakly_or_refused() {
        let dir = dir("correlate");
        let cfg = Config {
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        let known = OPERATIONS.iter().find(|o| o.name == "correlate").unwrap();
        let pair = (known.input)()["examples"][0].clone();
        let log = || std::fs::read_to_string(&cfg.audit_log).unwrap_or_default();

        let told = run(&cfg, "correlate", pair.clone()).unwrap();
        // The cap of 25, less a fifth of it: 6 of the 30 seconds.
        assert_eq!(
            told,
            json!({ "joined": true, "confidence": 20, "most": 25,
                "basis": ["vendor=acme", "time_window", "model=gate-9"] })
        );
        assert_eq!(log().lines().count(), 1);
        assert!(log().contains("correlate") && log().contains("gate-9"));

        for (radio, network) in [("acme", "globex"), (" ", " ")] {
            let mut other = pair.clone();
            other["radio"]["vendor"] = json!(radio);
            other["network"]["vendor"] = json!(network);
            let told = run(&cfg, "correlate", other).unwrap();
            assert_eq!(
                told,
                json!({ "joined": false, "confidence": 0, "most": 25, "basis": [] })
            );
        }
        assert_eq!(log().lines().count(), 1, "nothing was joined");

        let refused = |change: fn(&mut Value), why: &str| {
            let mut asked = pair.clone();
            change(&mut asked);
            let said = run(&cfg, "correlate", asked).unwrap_err();
            assert!(said.contains(why), "{said}");
        };
        refused(|p| p["network"]["simulated"] = json!(false), "simulated");
        refused(|p| p["radio"]["at"] = Value::Null, "no observed time");
        refused(|p| p["window"] = json!(1), "clock error 2s exceeds");
        refused(|p| p["radio"]["when"] = json!(1), "unknown field");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A rehearsal reads a caller's script too, so the stack of whoever asks does not bound it.
    #[test]
    fn a_rehearsal_has_the_stack_of_a_script() {
        let ask = || {
            let dir = dir("react-deep");
            let script = format!(
                "fn f(n) {{ {}f(n - 1){} }} f(1000)",
                "(".repeat(20),
                ")".repeat(20)
            );
            let input = json!({ "remote": "m", "job": "j", "script": script });
            let mut cfg = scanner(&dir, vec![]);
            let why = run(&cfg, "react", input.clone()).unwrap_err();
            assert!(why.contains("call each other more than"), "{why}");
            // A script that nobody can look up later is not run.
            cfg.audit_log = dir.clone();
            let why = run(&cfg, "react", input).unwrap_err();
            assert!(why.starts_with("not run, the audit log"), "{why}");
            std::fs::remove_dir_all(dir).unwrap();
        };
        let small = std::thread::Builder::new().stack_size(256 << 10);
        small.spawn(ask).unwrap().join().unwrap();
    }

    #[test]
    fn handlers_are_rehearsed_on_a_job_and_change_nothing() {
        let dir = dir("react");
        let found =
            |ip: u64| json!({ "type": "record", "data": { "ip": format!("192.0.2.{ip}") } });
        let page = |cursor: u64, finished: bool, events: Vec<Value>| json!({ "cursor": cursor, "missed": 0, "finished": finished, "events": events });
        let ask = |answers: Vec<Value>, size: u64, script: &str| {
            let mut cfg = scanner(&dir, answers);
            let scan = cfg.federation[0].scan.as_mut().unwrap();
            scan.events.as_mut().unwrap().page = size;
            // The operator would let a live handler do it. A rehearsal does not.
            cfg.federation[0].allow.push("masscan_jobs_cancel".into());
            let input = json!({ "remote": "m", "job": "j", "script": script });
            run(&cfg, "react", input)
        };
        let handler = "on(\"m.record\", |event| {
            let told = tool(\"m\", \"masscan_jobs_cancel\", #{ ip: event.data.ip });
            if told.planned { emit(\"would\", #{ ip: event.data.ip }); }
        });
        on(\"local.would\", |event| log(event.data.ip));";

        // Two pages, the second with the end. The call that changes something is listed and not made.
        let pages = vec![
            page(1, false, vec![found(1)]),
            page(2, true, vec![json!({ "type": "end" })]),
        ];
        let told = ask(pages, 1, handler).unwrap();
        assert_eq!(
            (&told["events"], &told["finished"], &told["cut"]),
            (&json!(2), &json!(true), &json!(false))
        );
        let firings = told["firings"].as_array().unwrap();
        assert_eq!(firings.len(), 2, "{told}");
        assert_eq!(firings[0]["calls"][0]["tool"], "masscan_jobs_cancel");
        assert_eq!(firings[0]["calls"][0]["made"], false);
        assert_eq!(firings[1]["event"]["name"], "local.would");
        let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
        let line = log.lines().find(|l| l.contains("\"react\"")).unwrap();
        assert!(line.contains(&hash(handler.as_bytes())), "{line}");
        let of = format!("\"of\":\"{}\"", crate::chain::hash_of(line));
        let end = log.lines().find(|l| l.contains(&of)).unwrap();
        assert!(end.contains("\"firings\":2"), "{end}");

        // A job that still runs is read as far as it has got.
        let told = ask(vec![page(1, false, vec![found(1)])], 9, handler).unwrap();
        assert_eq!(told["finished"], false);

        // Many firings are cut, within a page and at its end.
        let many = |n: u64| page(n, true, (0..n).map(found).collect());
        let told = ask(vec![many(502)], 999, "on(\"m.record\", |event| ());").unwrap();
        assert_eq!((&told["events"], &told["cut"]), (&json!(500), &json!(true)));
        let two =
            "on(\"m.*\", |event| ()); on(\"m.record\", |event| ()); on(\"m.r*\", |event| ());";
        let told = ask(vec![many(167)], 999, two).unwrap();
        assert_eq!(told["firings"].as_array().unwrap().len(), 500);
        assert_eq!((&told["events"], &told["cut"]), (&json!(167), &json!(true)));

        let none = ask(vec![], 1, "let nothing = 1;").unwrap_err();
        assert!(none.contains("registers no handler"), "{none}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// What a rehearsal of one page of events answers, asked by a desk that waits until `until`.
    fn rehearsed(
        name: &str,
        events: u64,
        script: &str,
        until: Option<Instant>,
        gone: bool,
    ) -> Value {
        let dir = dir(name);
        let found = |ip: u64| json!({ "type": "record", "data": { "ip": ip } });
        let page = json!({ "cursor": events, "missed": 0, "finished": true,
            "events": (0..events).map(found).collect::<Vec<_>>() });
        let cfg = scanner(&dir, vec![page]);
        let desk = Desk {
            cfg: &cfg,
            audit: Audit::new(&cfg.audit_log),
            caller: "test",
            gone: Arc::new(gone.into()),
            until,
        };
        let input = json!({ "remote": "m", "job": "j", "script": script });
        let told = desk.run("react", input).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        told
    }

    /// The first handler outlives the time of the one who asks. What it causes is not run any more.
    #[test]
    fn the_time_of_a_rehearsal_holds_inside_of_what_one_event_causes() {
        let script = r#"on("*", |e| { sleep(3); emit("again", 1); });"#;
        let until = Some(Instant::now() + Duration::from_secs(2));
        let told = rehearsed("react-slow", 1, script, until, false);
        assert_eq!((&told["events"], &told["cut"]), (&json!(1), &json!(true)));
        assert_eq!(told["firings"].as_array().unwrap().len(), 1);
        // A caller who went away is not waited for either.
        let told = rehearsed("react-gone", 1, script, None, true);
        assert_eq!((&told["events"], &told["cut"]), (&json!(0), &json!(true)));
    }

    /// Two events that lead to 381 firings each: the 500 of a rehearsal end inside the second.
    #[test]
    fn the_firings_of_a_rehearsal_are_counted_inside_of_what_one_event_causes() {
        let script = (0..20).map(|n| format!(r#"on("local.a", |e| {{ let of = {n}; }});"#));
        let emits = r#"on("m.record", |e| { for i in 0..19 { emit("a", i); } });"#;
        let script = script.chain([emits.into()]).collect::<String>();
        let told = rehearsed("react-many", 2, &script, None, false);
        assert_eq!((&told["events"], &told["cut"]), (&json!(2), &json!(true)));
        assert_eq!(told["firings"].as_array().unwrap().len(), 500);
        assert_eq!(told["sum"]["run"], 500);
    }

    #[test]
    fn a_rehearsal_ends_with_what_was_refused() {
        let script = r#"on("m.record", #{ limit: 5 }, |e| {});"#;
        let told = rehearsed("react-sum", 90, script, None, false);
        assert_eq!(
            (&told["finished"], &told["cut"]),
            (&json!(true), &json!(false))
        );
        assert_eq!(
            (&told["sum"]["run"], &told["sum"]["rate_limited"]),
            (&json!(5), &json!(85))
        );
    }

    #[test]
    fn the_log_is_checked_and_a_noted_line_is_looked_for() {
        let dir = dir("audit");
        let cfg = Config {
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        let why = run(&cfg, "audit", json!({})).unwrap_err();
        assert!(why.starts_with("the audit log cannot be checked"), "{why}");
        let audit = Audit::new(&cfg.audit_log);
        audit.record("log", "test", json!({}));
        audit.record("log", "test", json!({}));
        let text = std::fs::read_to_string(&cfg.audit_log).unwrap();
        let told = run(&cfg, "audit", json!({})).unwrap();
        assert_eq!(
            (&told["state"], &told["lines"]),
            (&json!("whole"), &json!(2))
        );
        assert!(told.get("noted").is_none());
        let hash = told["last"]["hash"].as_str().unwrap().to_uppercase();
        let held = |input| run(&cfg, "audit", input).unwrap()["noted"]["held"].clone();
        assert_eq!(held(json!({ "hash": hash })), true);
        assert_eq!(held(json!({ "line": text.lines().next() })), true);
        assert_eq!(held(json!({ "line": "another" })), false);
        for (input, wanted) in [
            (json!({ "hash": hash, "line": "x" }), "not both"),
            (json!({ "hash": "12" }), "64 hex digits"),
        ] {
            let why = run(&cfg, "audit", input).unwrap_err();
            assert!(why.contains(wanted), "{why}");
        }
        // The last line is cut off: the answer cannot show it, and says so.
        std::fs::write(&cfg.audit_log, text.split_inclusive('\n').next().unwrap()).unwrap();
        let cut = run(&cfg, "audit", json!({})).unwrap();
        assert_eq!((&cut["state"], &cut["lines"]), (&json!("whole"), &json!(1)));
        let limit = cut["limit"].as_str().unwrap();
        assert!(limit.contains("a cut end") && limit.contains("a deleted file"));
        assert_eq!(held(json!({ "hash": hash })), false);
        std::fs::write(&cfg.audit_log, &text).unwrap();
        // Nothing was written by all that. A check that is turned down leaves a line.
        assert_eq!(std::fs::read_to_string(&cfg.audit_log).unwrap(), text);
        let about = OPERATIONS.iter().find(|o| o.name == "audit").unwrap().about;
        assert!(about.contains(crate::chain::LIMIT), "{about}");
        let mut shut = cfg.clone();
        shut.modes.introspect = false;
        assert!(run(&shut, "audit", json!({})).is_err());
        let now = std::fs::read_to_string(&cfg.audit_log).unwrap();
        assert!(now[text.len()..].contains("\"asked\":\"audit\""), "{now}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_operation_describes_an_input_it_takes() {
        // An empty folder, or the operations that read a tree would read that of whoever tests.
        let dir = dir("examples");
        std::fs::create_dir_all(dir.join("root")).unwrap();
        let cfg = Config {
            root: dir.join("root"),
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        for operation in OPERATIONS {
            let told = json!(operation);
            assert_eq!(told["name"], operation.name);
            let input = &told["input"];
            assert_eq!(input, &(operation.input)());
            // The example is understood: what may fail is that nothing is configured.
            let why = run(&cfg, operation.name, input["examples"][0].clone());
            let why = why.err().unwrap_or_default();
            let taken = !why.contains("field") && !why.contains("invalid type");
            assert!(taken, "{why}");
            // Every property described is one it knows, and no other.
            let mut wrong = input["examples"][0].clone();
            wrong["surprise"] = 1.into();
            let why = run(&cfg, operation.name, wrong).unwrap_err();
            let known = input["properties"].as_object().unwrap();
            assert!(why.contains("surprise"), "{why}");
            let all = known.keys().all(|k| why.contains(&format!("`{k}`")));
            assert!(all, "{why}");
        }
        assert!(run(&cfg, "nope", json!({}))
            .unwrap_err()
            .contains("no operation"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
