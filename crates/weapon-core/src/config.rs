//! Runtime configuration.
//!
//! Resolution order: built-in defaults -> optional TOML file -> environment
//! overrides. Exec mode is off by default and must be turned on explicitly.

use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU16, NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{json, Map, Value};

use crate::capability::Danger;
use crate::library::LibraryEntry;
use crate::lookup::Lookups;
use crate::manager::Manager;
use crate::program::Programs;
use crate::remote::Effect;
use crate::risk::Dangers;
use crate::secret::Secret;
use crate::transport::Locals;
use weapon_cases::who::{Kind, Who};

/// Why no shell opens to anybody, and what the operator sets for one.
pub const NO_EXEC: &str = "exec mode is disabled; it takes `exec = true` under `[modes]` of the configuration or WEAPON_EXEC=1, and a token in WEAPON_EXEC_TOKEN";

/// How the operator opens what is marked `high`. It follows what [`Modes::permit`] says.
pub const ELEVATE: &str = "To open all that is high for one start, set WEAPON_ELEVATED=1; for every start, write `elevated = true` under `[modes]` of the configuration.";

/// Which exposure modes the server offers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Modes {
    /// Read-only introspection: discover and describe capabilities.
    pub introspect: bool,
    /// Orchestration: run capabilities, Rhai and the arsenal, work with a neighbour, ask a library.
    pub orchestrate: bool,
    /// Arbitrary command execution. Off by default; requires a token.
    pub exec: bool,
    /// Capabilities marked `high` may be invoked. Off by default.
    pub elevated: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            introspect: true,
            orchestrate: true,
            exec: false,
            elevated: false,
        }
    }
}

impl Modes {
    /// Refuses to run what is marked `high` while elevated mode is off. Every path that runs
    /// something with a danger asks here.
    pub fn permit(&self, id: &str, danger: Danger) -> Result<(), String> {
        if danger == Danger::High && !self.elevated {
            return Err(format!(
                "capability `{id}` is marked high danger and needs elevated mode"
            ));
        }
        Ok(())
    }
}

/// When a script ends that does not end by itself, and how large a value of it may grow. Reading the
/// script counts as well. A program or a call it waits for is not cut short: the bound holds from the
/// script's next step.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScriptLimits {
    /// The longest a script runs, waiting included.
    pub seconds: NonZeroU64,
    /// The most steps it takes, as Rhai counts them.
    pub operations: NonZeroU64,
    /// The same two for one handler of a reaction and one event.
    pub reaction_seconds: NonZeroU64,
    pub reaction_operations: NonZeroU64,
    /// The most bytes of text in one value, with everything inside it.
    pub text_bytes: NonZeroUsize,
    /// The most entries of lists, and of maps, in one value, with everything inside it.
    pub items: NonZeroUsize,
    /// The most variables of the script, and of each function that runs, at a time.
    pub variables: NonZeroUsize,
}

impl Default for ScriptLimits {
    fn default() -> Self {
        let most = |n| NonZeroU64::new(n).expect("a bound is not zero");
        let size = |n| NonZeroUsize::new(n).expect("a bound is not zero");
        Self {
            seconds: most(3600),
            operations: most(100_000_000),
            reaction_seconds: most(120),
            reaction_operations: most(1_000_000),
            text_bytes: size(1 << 20),
            items: size(100_000),
            variables: size(64),
        }
    }
}

/// A federated MCP endpoint (e.g. a running Majordomus server) that weapon
/// advertises alongside locally discovered capabilities.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteMcp {
    pub name: String,
    /// `http://…` of a server of its own, or `local:<name>` of one inside weapon. It is shown to
    /// callers and written to the log, so it holds no user and no password.
    #[serde(default)]
    pub url: String,
    /// In place of `url`: the program that is the server, and its arguments. weapon starts it at the
    /// first question and speaks with it over its standard input and output. No shell reads it. Callers
    /// learn only that there is one: `/summary` answers without a token.
    #[serde(default, skip_serializing_if = "Vec::is_empty", serialize_with = "yes")]
    pub command: Vec<String>,
    /// The folder the program starts in. Left out, it is the folder of the configuration file.
    #[serde(default, skip_serializing)]
    pub folder: PathBuf,
    /// The entry named no folder, so it is that of the configuration file. It is not a setting.
    #[serde(skip)]
    pub folder_left_out: bool,
    /// The names of the variables the program gets, such as `PATH`. It gets no others but those below.
    #[serde(default, skip_serializing)]
    pub pass_env: Vec<String>,
    /// The names of the variables that hold a secret of this program. Nothing else that weapon starts
    /// gets them.
    #[serde(default, skip_serializing)]
    pub secret_env: Vec<String>,
    #[serde(default)]
    pub description: String,
    /// Tools that may change something and may still be called.
    #[serde(default)]
    pub allow: Vec<String>,
    /// What a tool does, where its server does not say. It can also raise what the
    /// server says, and never lowers it.
    #[serde(default)]
    pub effects: BTreeMap<String, Effect>,
    /// Tools that ask a public source and may be called, although a third party learns the question.
    /// Only one of which its server says that it reads and destroys nothing.
    #[serde(default)]
    pub passive: Vec<String>,
    /// The hash of the tools the operator looked at (`weapon tools` tells it). When it is set,
    /// a server that publishes anything else is not used.
    #[serde(default)]
    pub contract: String,
    /// The tools the operator looked at, each with the hash that `weapon tools` tells. One that changes
    /// since waits again, and so does one that is new.
    #[serde(default, skip_serializing)]
    pub approved: BTreeMap<String, String>,
    /// Whether a tool that nobody looked at waits, or runs by what is said of its effect.
    #[serde(default)]
    pub new_tools: NewTools,
    /// Folders with the server's own programs. They are listed and never run by `invoke`,
    /// so that a scan goes through the server and its gate.
    #[serde(default)]
    pub sources: Vec<PathBuf>,
    /// How a scan is asked for, when the server is a scanner.
    #[serde(default)]
    pub scan: Option<ScanTools>,
    /// The scanners of a flow, in the order in which one hands its hosts to the next.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// Name of the environment variable that holds the bearer token. Never the token.
    #[serde(default)]
    pub token_env: String,
    /// How long one call may take.
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    /// How many seconds this caller waits for one answer, when it is in more of a hurry than the entry. A
    /// program that others share keeps the time of the entry. It is not a setting.
    #[serde(skip)]
    pub hurry: Option<u64>,
}

/// What happens to a tool that stands neither in `approved` nor under `contract`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewTools {
    /// It is listed and not called.
    #[default]
    Wait,
    /// It is called, when its effect allows it. For a server whose next tool you would approve unread.
    Run,
}

/// One scanner of a flow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The name of its `[[federation]]` entry.
    pub scanner: String,
    /// The ports it looks at, among those that are asked for. Left out, it looks at all of them.
    #[serde(default)]
    pub ports: Option<String>,
}

/// Which tools of a scanner plan, start and cancel a scan, under which names they take what
/// was permitted, and where their answers say what they will do. It is data: weapon builds
/// the arguments and reads the answers itself, and sends no argument that is not named here.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanTools {
    pub plan: String,
    pub start: String,
    pub cancel: String,
    /// The argument of `cancel` that takes the job.
    pub cancel_job: String,
    pub arguments: ScanArguments,
    /// JSON pointers into the answer of `plan`.
    pub answer: ScanAnswer,
    /// JSON pointer to the job's name in the answer of `start`.
    pub job: String,
    /// JSON pointer to the plan inside the answer of `start`.
    pub job_plan: String,
    /// How a job's events are read, for a scanner that tells them.
    #[serde(default)]
    pub events: Option<JobEvents>,
    /// How a job and what it found are read, for `weapon compare`.
    #[serde(default)]
    pub records: Option<JobRecords>,
}

/// The tools that tell a job and its records: their arguments, and JSON pointers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobRecords {
    /// The tool that tells one job. Its plan stands at `job_plan` of the scanner.
    pub job_tool: String,
    /// The tool that tells the records.
    pub tool: String,
    /// The arguments: the job, of both tools, then the records to skip and the size of a page.
    pub job: String,
    pub offset: String,
    pub limit: String,
    /// Pointer to the job's state, and the state of one that ran to its end.
    pub state: String,
    pub done: String,
    /// Pointer to the time the job was made, a number that grows.
    pub created: String,
    /// Pointer to the number of records the job has.
    pub count: String,
    /// Pointers into a page: the records, what `offset` takes for the next page (null after the
    /// last one), and how many records there are.
    pub records: String,
    pub next: String,
    pub total: String,
    /// Pointers into one record.
    pub ip: String,
    pub port: String,
    pub proto: String,
    pub status: String,
    pub service: String,
    pub banner: String,
    /// The statuses of a port that answered as open, or of a host that is up, and of a closed one.
    pub open: Vec<String>,
    pub closed: Vec<String>,
    /// The statuses of ports that gave no answer, so that nobody knows whether they are open, and the
    /// pointer to them: such a record can name many, `1-21,23`, and then has no port. For scanners
    /// that tell them.
    #[serde(default)]
    pub unanswered: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ports: Option<String>,
    /// Pointer to a job's own count of such ports, null when it cannot tell them. Without the pointer
    /// every job of the scanner tells them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silent: Option<String>,
    /// The services whose text is the same at every connection, so that it tells hosts apart.
    pub steady: Vec<String>,
    /// The protocols of a record that says only that a host is up. That links no hosts.
    pub presence: Vec<String>,
    pub page: u64,
}

/// The library that says which hosts belong together, and the largest graph it takes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Groups {
    /// The name of a `[[library]]`.
    pub library: String,
    /// Its capability that splits an undirected graph into connected components.
    pub capability: String,
    pub most_vertices: usize,
    pub most_edges: usize,
}

/// The tool that tells a job's events: its arguments, and JSON pointers into its answer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobEvents {
    pub tool: String,
    pub job: String,
    pub after: String,
    pub limit: String,
    pub wait: String,
    pub cursor: String,
    pub missed: String,
    pub events: String,
    pub finished: String,
    /// Pointers into one event.
    pub kind: String,
    pub data: String,
    /// The kinds of event a page shows in its own way, and pointers into the data of the one that
    /// tells a new state. `partial` stands in the job at the same place.
    #[serde(default)]
    pub kinds: Kinds,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub partial: Option<String>,
    #[serde(default)]
    pub progress: Progress,
    /// The most events of one page.
    pub page: u64,
    /// How long the server may wait for the first of them.
    pub wait_ms: u64,
    /// How the jobs themselves are found, for `weapon react` without `--job`.
    #[serde(default)]
    pub jobs: Option<JobList>,
}

/// The scanner's names for its kinds of event.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Kinds {
    pub record: Option<String>,
    pub state: Option<String>,
    pub progress: Option<String>,
}

/// Pointers into the data of an event that tells how far a scan is.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Progress {
    pub percent: Option<String>,
    pub sent: Option<String>,
    pub total: Option<String>,
    pub found: Option<String>,
}

impl ScanTools {
    /// Where a page finds what it shows of an event. What the table does not name is null.
    pub fn places(&self) -> Value {
        let (events, records) = (json!(self.events), json!(self.records));
        let fields = [
            "ip", "port", "ports", "proto", "status", "service", "banner",
        ];
        let record: Map<_, _> = fields
            .iter()
            .map(|f| ((*f).into(), records[f].clone()))
            .collect();
        let kinds = self.events.as_ref().map(|e| e.kinds.clone());
        let progress = self.events.as_ref().map(|e| e.progress.clone());
        json!({
            "kinds": kinds.unwrap_or_default(),
            "record": record,
            "open": records["open"],
            "unanswered": records["unanswered"],
            "state": events["state"],
            "reason": events["reason"],
            "partial": events["partial"],
            "progress": progress.unwrap_or_default(),
        })
    }
}

/// The tool that lists the jobs of a scanner, newest first: its arguments, and JSON pointers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobList {
    pub tool: String,
    /// The arguments: the most jobs of one page, and where the page before ended.
    pub limit: String,
    pub after: String,
    /// Pointers into the answer: the jobs, and what `after` takes for the next page.
    pub jobs: String,
    pub next: String,
    /// Pointers into one job.
    pub id: String,
    pub state: String,
    /// Where the job tells the label its start was given. Without it, a job whose start got no
    /// answer cannot be found.
    #[serde(default)]
    pub label: String,
    /// The states of a job that is not over.
    pub open: Vec<String>,
    pub page: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanArguments {
    pub targets: String,
    pub exclude: String,
    pub ports: String,
    pub rate: String,
    pub seconds: String,
    pub offline: String,
    /// The run's own name, by which the server knows a repeated request.
    pub key: String,
    /// Takes the same name once more, for a server that shows it in its list of jobs.
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanAnswer {
    pub ranges: String,
    pub ports: String,
    pub rate: String,
    /// Whether the scanner will send anything: true or false.
    pub transmits: String,
    pub fingerprint: String,
    /// Why the server itself would refuse, or null.
    pub refusal: String,
    /// Where a scanner that hands the work to others lists them, each with its `scanner`, `ports` and
    /// `rate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<String>,
}

fn yes<S: Serializer>(_: &[String], to: S) -> Result<S::Ok, S::Error> {
    to.serialize_bool(true)
}

fn default_timeout() -> u64 {
    60
}

/// The server inside weapon that runs flows.
const FLOW: &str = "local:flow";

impl RemoteMcp {
    fn is_flow(&self) -> bool {
        self.url == FLOW || !self.steps.is_empty()
    }
}

impl Default for RemoteMcp {
    fn default() -> Self {
        Self {
            name: String::new(),
            url: String::new(),
            command: Vec::new(),
            folder: PathBuf::new(),
            folder_left_out: false,
            pass_env: Vec::new(),
            secret_env: Vec::new(),
            hurry: None,
            description: String::new(),
            allow: Vec::new(),
            effects: BTreeMap::new(),
            passive: Vec::new(),
            contract: String::new(),
            approved: BTreeMap::new(),
            new_tools: NewTools::default(),
            sources: Vec::new(),
            scan: None,
            steps: Vec::new(),
            token_env: String::new(),
            timeout_seconds: default_timeout(),
        }
    }
}

impl RemoteMcp {
    /// Whether the entry names one way to its server, and nothing that belongs to the other. `all` are
    /// the entries of the configuration: the tokens they name are weapon's own.
    pub(crate) fn one_way(&self, all: &[Self]) -> Result<(), String> {
        let wrong = |why: &str| Err(format!("the server {} {why}", self.name));
        if self.name.contains('/') {
            return wrong("has a slash in its name, and the id of a tool is server/tool");
        }
        match (self.url.is_empty(), self.command.is_empty()) {
            (false, false) => {
                return wrong("names both `url` and `command`; keep the one it is reached by")
            }
            (true, true) => {
                return wrong("names no `url` and no `command`, so nobody knows how to reach it")
            }
            (false, true)
                if !self.pass_env.is_empty()
                    || !self.secret_env.is_empty()
                    || !self.folder.as_os_str().is_empty() =>
            {
                return wrong("has a `url`; `folder`, `pass_env` and `secret_env` are for a `command`")
            }
            (false, true) => return Ok(()),
            (true, false) if self.command[0].is_empty() => {
                return wrong("has a `command` whose first word, the program, is empty")
            }
            (true, false) if !self.token_env.is_empty() => {
                return wrong("has a `command`; name the variable with its token in `secret_env`, and not in `token_env`")
            }
            (true, false) => {}
        }
        let own = ["WEAPON_LOCAL_TOKEN", "WEAPON_EXEC_TOKEN", "WEAPON_TOKEN"];
        for name in self.pass_env.iter().chain(&self.secret_env) {
            if name.is_empty() || name.contains(['=', '\0']) {
                return wrong("names something else than a variable in `pass_env` or `secret_env`");
            }
            if own.contains(&name.as_str()) || all.iter().any(|r| r.token_env == *name) {
                return wrong(&format!(
                    "asks for {name}, which holds a token of weapon; no program gets it"
                ));
            }
            // Its own entry is one of them.
            let holders = all.iter().filter(|r| r.secret_env.contains(name)).count();
            if holders > usize::from(self.secret_env.contains(name)) {
                return wrong(&format!(
                    "asks for {name}, which is in `secret_env` of another server; only one gets it"
                ));
            }
        }
        for name in &self.pass_env {
            let big = name.to_uppercase();
            let secret = ["TOKEN", "SECRET", "PASSWORD", "KEY", "CREDENTIAL"];
            if self.secret_env.contains(name) || secret.iter().any(|s| big.contains(s)) {
                return wrong(&format!(
                    "passes {name} in `pass_env`, which looks like a secret; name it in `secret_env` alone, so that nothing else weapon starts gets it"
                ));
            }
        }
        Ok(())
    }

    /// Refuses an address with a user or a password in it. The reason does not repeat it.
    fn bare(&self) -> Result<(), String> {
        let rest = self
            .url
            .split_once("://")
            .map_or(&*self.url, |(_, rest)| rest);
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        match host.contains('@') {
            false => Ok(()),
            true => Err(format!(
                "the `url` of the server {} holds a user or a password, and an address is shown to callers; name the variable that holds its token in `token_env`",
                self.name
            )),
        }
    }
}

/// The fewest characters of a token of a principal. 32 hexadecimal digits hold 128 random bits.
const SHORTEST: usize = 32;

/// A person, a service or an agent that weapon can tell from others by a token of their own. It opens the
/// same doors as the local token.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Principal {
    pub id: String,
    pub kind: Kind,
    /// The person an agent acts for, by their `id`.
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub acts_for: Option<String>,
    /// When the right ends. Without it, it lasts as long as the entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<DateTime<Utc>>,
    /// The variable that holds the token. Unset, nobody can show it.
    #[serde(default)]
    pub token_env: String,
    #[serde(skip)]
    pub token: Secret,
}

impl Principal {
    pub fn who(&self) -> Who {
        Who {
            id: self.id.clone(),
            kind: self.kind,
            acts_for: self.acts_for.clone(),
        }
    }
}

/// Somebody with a key that weapon does not have: a program on another machine, or the recipient of an export.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Witness {
    pub name: String,
    /// The public key, as `ssh-keygen` writes it: the kind and the key, without a comment.
    pub key: String,
    /// The program that reaches the witness, and its words. It reads a statement and answers it with a
    /// signature. Without it the statement is signed and handed back by hand.
    #[serde(default)]
    pub command: Vec<String>,
}

impl Witness {
    /// Its name and its key become one line of a list of signers, so neither may hold more than itself.
    fn fits(&self) -> Result<(), String> {
        let wrong = |why: &str| Err(format!("the witness `{}` {why}", self.name));
        if !weapon_verify::statement::is_name(&self.name) {
            return wrong("needs a `name` of letters, digits and . _ @ -");
        }
        let parts: Vec<_> = self.key.split(' ').collect();
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"+/=-@.".contains(&b);
        let whole = |p: &&str| !p.is_empty() && p.bytes().all(plain);
        match parts.len() == 2 && parts.iter().all(whole) {
            true => Ok(()),
            false => wrong("needs a `key` of two words, such as `ssh-ed25519 AAAA...`"),
        }
    }
}

/// Full configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// The folder whose scripts and recipes become tools.
    pub root: PathBuf,
    /// The folder of the file this was read from; empty without one. It is not a setting.
    #[serde(skip)]
    pub base: PathBuf,
    /// The servers inside weapon that a `[[federation]]` entry may name. It is not a setting.
    #[serde(skip)]
    pub locals: Locals,
    /// Who runs the passive programs of the arsenal for a caller. It is not a setting.
    #[serde(skip)]
    pub asks: Lookups,
    /// How many passive programs of the arsenal may run at once for the callers of `lookup`, in each
    /// process of weapon. 0: none.
    pub lookups: usize,
    /// The servers that weapon started by a `command`, one process for all callers. It is not a setting.
    #[serde(skip)]
    pub programs: Programs,
    /// The file with the authorization of the test (`engagement.example.toml`). Empty: no scan and
    /// no active program of the arsenal starts. Recipes, scripts and passive programs do not ask it.
    pub engagement: PathBuf,
    /// Libraries of other projects, loaded when they are first asked.
    #[serde(rename = "library")]
    pub libraries: Vec<LibraryEntry>,
    /// Who groups the hosts of a scan. Without it they are not grouped.
    pub groups: Option<Groups>,
    /// Directory holding vendored submodules (scanned in addition to `root`).
    pub modules_dir: PathBuf,
    /// HTTP bind address. Keep it on loopback unless you know what you are doing.
    pub bind: String,
    /// Enabled exposure modes.
    pub modes: Modes,
    /// The danger of single capabilities by their identifier, where the operator knows better than
    /// the signs that weapon finds. Each entry gives its reason, which callers see and the log keeps.
    pub danger: Dangers,
    /// The bounds of a script, whoever starts it.
    pub script: ScriptLimits,
    /// JSONL audit log path. A relative one starts at the folder of the configuration file, and
    /// without a file at the current folder.
    pub audit_log: PathBuf,
    /// The folder whose files `take_over` may copy into a case, such as images of disks. Empty: none. It may not
    /// lie in a tree that weapon examines.
    pub intake: PathBuf,
    /// After how many days a job of nmap or of a flow is deleted once nothing of it runs. Without it
    /// every job is kept.
    pub keep_jobs_days: Option<NonZeroU16>,
    /// Directory of Rhai pipeline scripts (relative paths resolve under `root`).
    pub rhai_dir: PathBuf,
    /// Directory of native plugins (.so/.dll/.dylib). Empty, the default, loads none. Loading
    /// runs their code, so a folder inside the tree that is read is refused.
    pub plugins_dir: PathBuf,
    /// Maximum directory depth for discovery.
    pub max_depth: usize,
    /// Token required to use exec mode over HTTP (empty means exec stays off).
    #[serde(default, skip_serializing)]
    pub exec_token: Secret,
    /// What a caller of the HTTP server shows for anything but a read. Empty: `weapon serve`
    /// makes a new one at each start and writes it beside the audit log.
    #[serde(default, skip_serializing)]
    pub local_token: Secret,
    /// Who may show a token of their own instead of the local one, so that the log and the cases say who
    /// worked and not only through which door.
    #[serde(default, rename = "principal", skip_serializing_if = "Vec::is_empty")]
    pub principals: Vec<Principal>,
    /// Who signs how far a case stood, so that somebody else can tell whether it was changed since.
    #[serde(default, rename = "witness", skip_serializing_if = "Vec::is_empty")]
    pub witnesses: Vec<Witness>,
    /// The management systems that weapon may ask for a measure on a device.
    #[serde(default, rename = "manager", skip_serializing_if = "Vec::is_empty")]
    pub managers: Vec<Manager>,
    /// Who runs this process, for the command line and `weapon mcp`; [`Config::myself`] finds it. A server
    /// asks each caller instead. It is not a setting.
    #[serde(skip)]
    pub me: Option<Who>,
    /// Origins of web pages, besides this server's own, that may open `/live`.
    #[serde(default)]
    pub live_origins: Vec<String>,
    /// Federated MCP endpoints.
    #[serde(default)]
    pub federation: Vec<RemoteMcp>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            root: home_dir().join("dev"),
            base: PathBuf::new(),
            locals: Locals::default(),
            asks: Lookups::default(),
            lookups: 4,
            programs: Programs::default(),
            engagement: PathBuf::new(),
            libraries: Vec::new(),
            groups: None,
            modules_dir: PathBuf::from("external"),
            bind: "127.0.0.1:8787".into(),
            modes: Modes::default(),
            danger: Dangers::default(),
            script: ScriptLimits::default(),
            audit_log: PathBuf::from(".weapon/audit.jsonl"),
            intake: PathBuf::new(),
            keep_jobs_days: None,
            rhai_dir: PathBuf::from(".weapon/scripts"),
            plugins_dir: PathBuf::new(),
            max_depth: 4,
            exec_token: Secret::default(),
            local_token: Secret::default(),
            principals: Vec::new(),
            witnesses: Vec::new(),
            managers: Vec::new(),
            me: None,
            live_origins: Vec::new(),
            federation: Vec::new(),
        }
    }
}

/// Every link on the way of a path, each where it really lies, and where the path ends. A link that
/// leads to a link counts as both: looking only at the first and the last place misses one between.
pub(crate) fn follow(path: &Path) -> (Vec<PathBuf>, PathBuf) {
    /// As many as the system itself follows, so a circle ends.
    const MOST: usize = 40;
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let mut links = Vec::new();
    let mut at = if path.is_relative() {
        real(Path::new("."))
    } else {
        PathBuf::new()
    };
    let parts = |p: &Path| -> Vec<PathBuf> {
        let parts = p.components().rev();
        parts.map(|c| PathBuf::from(c.as_os_str())).collect()
    };
    let mut rest = parts(path);
    while let Some(part) = rest.pop() {
        if part == Path::new("..") {
            at.pop();
            continue;
        }
        let next = at.join(&part);
        match std::fs::read_link(&next) {
            Ok(to) if links.len() < MOST => {
                links.push(real(&at).join(&part));
                rest.extend(parts(&to));
            }
            _ => at = next,
        }
    }
    (links, real(&at))
}

impl Config {
    /// Each system has its own name and a secret that nothing else uses.
    fn managers_fit(&self) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for one in &self.managers {
            one.fits()?;
            let mut others = self.federation.iter().flat_map(|r| {
                let given = r.pass_env.iter().chain(&r.secret_env);
                given.chain([&r.token_env])
            });
            let mut people = self.principals.iter().map(|p| &p.token_env);
            let own = ["WEAPON_LOCAL_TOKEN", "WEAPON_EXEC_TOKEN", "WEAPON_TOKEN"];
            if own.contains(&one.secret_env.as_str())
                || others.any(|n| *n == one.secret_env)
                || people.any(|n| *n == one.secret_env)
            {
                return Err(format!(
                    "the manager `{}` names in `secret_env` a variable that has another use",
                    one.name
                ));
            }
            if !names.insert(one.name.clone()) {
                return Err(format!("two managers are named `{}`", one.name));
            }
        }
        Ok(())
    }

    /// Read the relative paths of a file from its folder `base`, wherever weapon was started.
    /// Read from the current folder, the same file would close the sources of a scanner here and
    /// leave them open there. `modules_dir` and `rhai_dir` lie in `root` as before.
    ///
    /// A source that is not there is an error: it would close nothing, and the scanner it was meant
    /// for would run.
    fn settle(&mut self, base: &Path) -> Result<(), String> {
        for entry in &self.federation {
            entry.bare()?;
            entry.one_way(&self.federation)?;
        }
        for entry in self.federation.iter_mut().filter(|e| !e.command.is_empty()) {
            entry.folder_left_out = entry.folder.as_os_str().is_empty();
            entry.folder = base.join(expand_tilde(&entry.folder));
            // A bare name is looked for in PATH when it is started.
            if entry.command[0].contains('/') {
                let program = base.join(expand_tilde(Path::new(&entry.command[0])));
                entry.command[0] = program.display().to_string();
            }
        }
        self.danger.whole()?;
        let mut names = BTreeSet::new();
        if let Some(twice) = self
            .witnesses
            .iter()
            .find(|w| !names.insert(w.name.clone()))
        {
            return Err(format!("two witnesses are named `{}`", twice.name));
        }
        self.managers_fit()?;
        for one in &mut self.witnesses {
            one.fits()?;
            if one.command.first().is_some_and(|c| c.contains('/')) {
                let program = base.join(expand_tilde(Path::new(&one.command[0])));
                one.command[0] = program.display().to_string();
            }
        }
        let sources = self.federation.iter_mut().flat_map(|f| &mut f.sources);
        let libraries = self.libraries.iter_mut().map(|l| &mut l.path);
        let own = [
            &mut self.root,
            &mut self.audit_log,
            &mut self.engagement,
            &mut self.intake,
        ];
        for path in sources.chain(libraries).chain(own) {
            if !path.as_os_str().is_empty() {
                *path = base.join(expand_tilde(path));
            }
        }
        for source in self.federation.iter_mut().flat_map(|f| &mut f.sources) {
            let missing = |e| {
                let source = source.display();
                format!("`sources` names {source}, which would close nothing: {e}")
            };
            *source = source.canonicalize().map_err(missing)?;
        }
        for flow in self.federation.iter().filter(|f| f.is_flow()) {
            let wrong = |why: String| format!("the flow `{}`: {why}", flow.name);
            self.steps_fit(flow).map_err(wrong)?;
        }
        self.base = base.into();
        Ok(())
    }

    /// Whether the steps of a flow can work together.
    fn steps_fit(&self, flow: &RemoteMcp) -> Result<(), String> {
        if flow.url != FLOW || flow.steps.len() < 2 {
            return Err(format!(
                "it takes `url = \"{FLOW}\"` and two `steps` or more"
            ));
        }
        let mut own = 0;
        for step in &flow.steps {
            let name = &step.scanner;
            let scanner = self.federation.iter().find(|r| r.name == *name);
            let scanner = scanner.filter(|r| r.scan.is_some() && !r.is_flow());
            let scanner = scanner.ok_or_else(|| format!("its step `{name}` is no scanner"))?;
            // The process that keeps a flow is another one than the process that ends what it left.
            if !scanner.command.is_empty() {
                return Err(format!(
                    "its step `{name}` is started by a `command`, so nobody but the flow could stop its jobs"
                ));
            }
            own += usize::from(scanner.url.starts_with(crate::transport::LOCAL));
        }
        match own {
            0 | 1 => Ok(()),
            _ => Err(
                "two of its steps are programs that weapon runs, and one of them runs at a time"
                    .into(),
            ),
        }
    }

    /// Whether the audit log, and the local token beside it, stay where the configuration puts
    /// them. The examined tree may have planted a link that leads them elsewhere; a link above the
    /// tree and the configuration is the operator's own.
    pub fn log_stays(&self) -> Result<(), String> {
        let mut trees = vec![self.root.as_path()];
        if !self.base.as_os_str().is_empty() {
            trees.push(&self.base);
        }
        if self.audit_log.is_relative() {
            trees.push(Path::new("."));
        }
        let trees: Vec<_> = trees.iter().filter_map(|t| t.canonicalize().ok()).collect();
        let (links, _) = follow(&self.audit_log);
        match links.iter().find(|l| trees.iter().any(|t| l.starts_with(t))) {
            None => Ok(()),
            Some(link) => Err(format!(
                "the audit log would be written through the link {}; name another place in `audit_log`",
                link.display()
            )),
        }
    }

    /// The trees that weapon examines, whole and without links. What lies there may be anybody's. A
    /// module may be a link that leads elsewhere, and discovery goes there.
    pub(crate) fn examined(&self) -> Vec<PathBuf> {
        let modules = self.root.join(&self.modules_dir);
        let mut trees = vec![self.root.clone(), modules.clone()];
        let each = std::fs::read_dir(modules).into_iter().flatten().flatten();
        trees.extend(each.map(|m| m.path()).filter(|m| m.is_dir()));
        trees.iter().filter_map(|t| t.canonicalize().ok()).collect()
    }

    /// The folder whose files may be taken over. A file of an examined tree may be anybody's.
    pub(crate) fn taken_from(&self) -> Result<PathBuf, String> {
        if self.intake.as_os_str().is_empty() {
            return Err(
                "`intake` of the configuration names no folder, so no file is taken over".into(),
            );
        }
        let folder = self.intake.canonicalize();
        let folder = folder.map_err(|e| format!("the folder that `intake` names: {e}"))?;
        match self.examined().iter().any(|tree| folder.starts_with(tree)) {
            true => Err("the folder that `intake` names lies in a tree that weapon examines; name one outside".into()),
            false => Ok(folder),
        }
    }

    /// Whether there is a folder to look in. Without it every list would be empty.
    pub fn has_root(&self) -> Result<(), String> {
        let missing = || {
            let root = self.root.display();
            format!("the root {root} is not a folder; name one with --root")
        };
        self.root.is_dir().then_some(()).ok_or_else(missing)
    }

    /// Load configuration from an optional TOML file, then apply environment
    /// overrides. A named file that cannot be read, or holds an unknown key, is an error.
    pub fn load(path: Option<&Path>) -> anyhow::Result<Self> {
        let mut cfg = match path {
            Some(p) => {
                let named = |e: &dyn std::fmt::Display| anyhow::anyhow!("{}: {e}", p.display());
                let text = std::fs::read_to_string(p).map_err(|e| named(&e))?;
                let mut cfg: Config = toml::from_str(&text).map_err(|e| {
                    // Not the line itself, as `e` would quote it: a token can stand there.
                    let before = e.span().map_or("", |at| &text[..at.start]);
                    let at = before.matches('\n').count() + 1;
                    // The head of a table is told: it names what lacks a field.
                    let line = text.lines().nth(at - 1).unwrap_or_default().trim();
                    let head = line.starts_with('[') && !line.contains(['"', '\'']);
                    let head = if head {
                        format!(" {line}")
                    } else {
                        String::new()
                    };
                    // A table copied from an older version lacks what weapon has learned to ask.
                    let lacks = e.message().starts_with("missing field");
                    let hint = ["", "; add it as weapon.example.toml has it"][usize::from(lacks)];
                    named(&format!("line {at}{head}: {}{hint}", e.message()))
                })?;
                // The file itself, not a link to it: the paths in it were written for its folder.
                let whole = p.canonicalize()?;
                let folder = whole.parent().expect("a file lies in a folder");
                cfg.settle(folder).map_err(|e| named(&e))?;
                cfg
            }
            None => Config::default(),
        };
        cfg.apply_env().map_err(anyhow::Error::msg)?;
        cfg.principals_fit().map_err(anyhow::Error::msg)?;
        cfg.root = expand_tilde(&cfg.root);
        Ok(cfg)
    }

    /// Apply `WEAPON_*` environment overrides in place. One that cannot be read is an error. It names
    /// the variable and never repeats the value, since a token may stand in the wrong one.
    pub fn apply_env(&mut self) -> Result<(), String> {
        if let Some(v) = std::env::var_os("WEAPON_ROOT") {
            self.root = v.into();
        }
        if let Some(v) = env_text("WEAPON_BIND")? {
            self.bind = v;
        }
        if let Some(v) = std::env::var_os("WEAPON_MODULES_DIR") {
            self.modules_dir = v.into();
        }
        self.modes.exec |= env_flag("WEAPON_EXEC")?;
        if let Some(v) = env_text("WEAPON_EXEC_TOKEN")? {
            self.exec_token = v.into();
        }
        self.modes.elevated |= env_flag("WEAPON_ELEVATED")?;
        if let Some(v) = env_text("WEAPON_LOCAL_TOKEN")? {
            self.local_token = v.into();
        }
        let named = self.principals.iter_mut();
        for one in named.filter(|p| !p.token_env.is_empty()) {
            if let Some(v) = env_text(&one.token_env)? {
                one.token = v.into();
            }
        }
        if let Some(v) = env_text("WEAPON_LIVE_ORIGINS")? {
            self.live_origins = v.split_whitespace().map(String::from).collect();
        }
        if let Some(v) = env_text("WEAPON_MAX_DEPTH")? {
            let depth = v.parse();
            self.max_depth = depth.map_err(|_| {
                "WEAPON_MAX_DEPTH cannot be read; it takes a whole number, such as 4"
            })?;
        }
        Ok(())
    }

    /// How this server is asked for a scan, when it is a scanner.
    pub fn scanner(&self, remote: &str) -> Option<&ScanTools> {
        let entry = self.federation.iter().find(|r| r.name == remote);
        entry.and_then(|r| r.scan.as_ref())
    }

    /// How the events of this scanner's jobs are read.
    pub fn job_events(&self, remote: &str) -> Result<&JobEvents, String> {
        let events = self.scanner(remote).and_then(|s| s.events.as_ref());
        events.ok_or_else(|| format!("the configuration does not say how {remote} tells events"))
    }

    /// How this scanner's jobs are listed and stopped.
    pub fn job_list(&self, remote: &str) -> Result<(&ScanTools, &JobList), String> {
        let scan = self.scanner(remote);
        let both = scan.and_then(|s| Some((s, s.events.as_ref()?.jobs.as_ref()?)));
        both.ok_or_else(|| format!("the configuration does not say how {remote} lists its jobs"))
    }

    /// How this scanner's jobs and records are read.
    pub fn job_records(&self, remote: &str) -> Result<(&ScanTools, &JobRecords), String> {
        let scan = self.scanner(remote);
        let both = scan.and_then(|s| Some((s, s.records.as_ref()?)));
        both.ok_or_else(|| format!("the configuration does not say how {remote} tells records"))
    }

    /// The scanner that is meant when none is named: the only one there is.
    pub fn only_scanner(&self) -> Result<&str, String> {
        let mut all = self.federation.iter().filter(|r| r.scan.is_some());
        match (all.next(), all.next()) {
            (Some(one), None) => Ok(&one.name),
            _ => Err("name the scanner: the configuration has none, or more than one".into()),
        }
    }

    /// Refuses a caller that wants to see what there is while `modes.introspect` is off.
    pub fn may_look(&self) -> Result<(), String> {
        let open = self.modes.introspect.then_some(());
        open.ok_or_else(|| "introspect mode is disabled".into())
    }

    /// Refuses whoever has no right any more. A session outlives the moment in which a token was shown, so
    /// this is asked before each thing that runs. The right of an agent ends with that of its person.
    pub fn in_force(&self, who: Option<&Who>) -> Result<(), String> {
        self.in_force_at(who, Utc::now())
    }

    /// Whether the one who permitted a measure is still a person of the configuration whose right holds.
    pub fn still_a_person(&self, who: Option<&Who>) -> Result<(), String> {
        let there = self
            .principals
            .iter()
            .any(|p| p.kind == Kind::Person && who.is_some_and(|w| w.id == p.id));
        if !there {
            return Err(
                "the one who authorized it is no longer a person of the configuration".into(),
            );
        }
        self.in_force(who)
    }

    /// The same at a time. Modelled in `lean/Weapon/Who.lean`.
    pub fn in_force_at(&self, who: Option<&Who>, now: DateTime<Utc>) -> Result<(), String> {
        let of = |who: &Who, id: &str| id == who.id || Some(id) == who.acts_for.as_deref();
        let mut all = self.principals.iter();
        let ended = all.find_map(|p| {
            let theirs = who.is_some_and(|who| of(who, &p.id));
            p.until
                .filter(|end| theirs && *end <= now)
                .map(|end| (&p.id, end))
        });
        match ended {
            Some((id, end)) => Err(format!("the right of `{id}` ended {end}")),
            None => Ok(()),
        }
    }

    /// Refuses a caller that wants to run something while `modes.orchestrate` is off.
    pub fn may_run(&self) -> Result<(), String> {
        let open = self.modes.orchestrate.then_some(());
        open.ok_or_else(|| "orchestrate mode is disabled".into())
    }

    /// Refuses a tool that weapon chose and that changes a server, unless the operator allows it.
    pub fn may_change(&self, remote: &str, tool: &str) -> Result<(), String> {
        self.may_run()?;
        let mut entries = self.federation.iter().filter(|r| r.name == remote);
        if entries.any(|r| r.allow.iter().any(|t| t == tool)) {
            return Ok(());
        }
        Err(format!(
            "`{tool}` is not in `allow` for {remote}; the operator adds \"{tool}\" to `allow` of that [[federation]] entry"
        ))
    }

    /// The variables that hold weapon's own secrets. No program it starts gets them.
    pub fn secrets(&self) -> Vec<String> {
        let mut all = secrets(&self.federation);
        let own = self.principals.iter().map(|p| p.token_env.clone());
        all.extend(own.filter(|name| !name.is_empty()));
        all.extend(self.managers.iter().map(|m| m.secret_env.clone()));
        all
    }

    /// Whether the principals can be told apart, and whether their tokens stay with weapon.
    fn principals_fit(&self) -> Result<(), String> {
        let mut seen: Vec<&Principal> = Vec::new();
        for one in &self.principals {
            let wrong = |why: &str| Err(format!("the principal `{}` {why}", one.id));
            if !weapon_verify::statement::is_name(&one.id) {
                return wrong("needs an `id` of letters, digits and . _ @ -");
            }
            let person = |id: &String| {
                let mut all = self.principals.iter();
                all.any(|p| p.id == *id && p.kind == Kind::Person)
            };
            match (one.kind, &one.acts_for) {
                (Kind::Agent, None) => {
                    return wrong("is an agent; name in `for` the person it acts for")
                }
                (Kind::Agent, Some(id)) if !person(id) => {
                    return wrong("acts for somebody who is no principal of the kind `person`")
                }
                (Kind::Person | Kind::Service, Some(_)) => {
                    return wrong("has `for`, and only an agent acts for somebody")
                }
                _ => {}
            }
            let taken = ["WEAPON_LOCAL_TOKEN", "WEAPON_EXEC_TOKEN", "WEAPON_TOKEN"];
            let given = |r: &RemoteMcp| {
                let mut all = r.pass_env.iter().chain(&r.secret_env).chain([&r.token_env]);
                all.any(|name| *name == one.token_env)
            };
            if !one.token_env.is_empty()
                && (taken.contains(&one.token_env.as_str()) || self.federation.iter().any(given))
            {
                return wrong("names in `token_env` a variable that has another use");
            }
            let token = one.token.reveal();
            if one.token.is_set() && token.len() < SHORTEST {
                return wrong(&format!("has a token of less than {SHORTEST} characters"));
            }
            let own = [&self.local_token, &self.exec_token].map(Secret::reveal);
            let same = |other: &&Principal| {
                other.id == one.id || (one.token.is_set() && other.token.reveal() == token)
            };
            if seen.iter().any(same) || (one.token.is_set() && own.contains(&token)) {
                return wrong(
                    "shares its `id` or its token with another, so nobody could tell them apart",
                );
            }
            seen.push(one);
        }
        Ok(())
    }

    /// Who runs this process, for the command line and for `weapon mcp`: the one whose token stands in
    /// WEAPON_TOKEN. A token that is nobody's is an error, or the work would be noted without a name.
    pub fn myself(&self) -> Result<Option<Who>, String> {
        let shown = env_text("WEAPON_TOKEN")?.unwrap_or_default();
        self.of_token(&shown)
    }

    fn of_token(&self, shown: &str) -> Result<Option<Who>, String> {
        if shown.is_empty() {
            return Ok(None);
        }
        let known = self.knows(&shown.into()).and_then(|known| known.who());
        let nobody = "WEAPON_TOKEN holds a token of no [[principal]] of the configuration, or of one whose `until` has passed";
        known.map(Some).ok_or_else(|| nobody.into())
    }

    /// True when exec mode is both enabled and protected by a non-empty token.
    pub fn exec_allowed(&self) -> bool {
        self.modes.exec && self.exec_token.is_set()
    }
}

/// The text of a variable, if it is set.
pub(crate) fn env_text(key: &str) -> Result<Option<String>, String> {
    let text = std::env::var_os(key).map(|v| v.into_string());
    text.transpose()
        .map_err(|_| format!("{key} cannot be read; it takes text in UTF-8"))
}

/// Whether a variable turns its mode on. Only the four words do, as they are written here: another
/// spelling opens nothing and is an error.
fn env_flag(key: &str) -> Result<bool, String> {
    match env_text(key)?.as_deref() {
        Some("1" | "true" | "yes" | "on") => Ok(true),
        None | Some("" | "0" | "false" | "no" | "off") => Ok(false),
        Some(_) => Err(format!(
            "{key} cannot be read; it takes 1, true, yes or on, in small letters, to turn the mode on, and 0, false, no or off to leave it as the configuration has it"
        )),
    }
}

fn secrets(federation: &[RemoteMcp]) -> Vec<String> {
    let own = ["WEAPON_LOCAL_TOKEN", "WEAPON_EXEC_TOKEN", "WEAPON_TOKEN"].map(String::from);
    let remote = federation
        .iter()
        .flat_map(|r| r.secret_env.iter().chain([&r.token_env]).cloned());
    own.into_iter()
        .chain(remote.filter(|name| !name.is_empty()))
        .collect()
}

/// Best-effort home directory from the environment (no extra dependency).
pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Expand a leading `~` to the home directory.
pub fn expand_tilde(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    if s == "~" {
        return home_dir();
    }
    p.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_safe() {
        let cfg = Config::default();
        assert!(cfg.modes.introspect);
        assert!(cfg.modes.orchestrate);
        assert!(!cfg.modes.exec, "exec must be off by default");
        assert_eq!(cfg.plugins_dir, PathBuf::new());
        assert!(!cfg.exec_allowed(), "exec without a token is not allowed");
        let loopback = cfg.bind.starts_with("127.0.0.1");
        assert!(loopback, "default bind must be loopback");
    }

    #[test]
    fn a_file_is_taken_over_only_from_a_folder_that_was_named_for_it() {
        let dir = std::env::temp_dir().join(format!("weapon-intake-{}", std::process::id()));
        for folder in ["tree/inside", "intake"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let mut cfg = Config {
            root: dir.join("tree"),
            ..Config::default()
        };
        assert!(cfg.taken_from().unwrap_err().contains("names no folder"));
        cfg.intake = dir.join("intake");
        assert!(cfg.taken_from().unwrap().ends_with("intake"));
        // A link into the tree is the tree.
        std::os::unix::fs::symlink(dir.join("tree/inside"), dir.join("link")).unwrap();
        for inside in ["tree", "tree/inside", "link"] {
            cfg.intake = dir.join(inside);
            assert!(cfg.taken_from().unwrap_err().contains("examines"));
        }
        cfg.intake = dir.join("none");
        assert!(cfg
            .taken_from()
            .unwrap_err()
            .contains("that `intake` names"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tilde_expands() {
        let _g = ENV_LOCK.lock().unwrap();
        let got = expand_tilde(Path::new("~/dev"));
        assert_eq!(got, home_dir().join("dev"));
    }

    /// A misspelt switch would leave a mode on, and a misspelt pin would drop it, without a word.
    #[test]
    fn a_misspelt_key_is_refused() {
        let server = "[[federation]]\nname = \"a\"\nurl = \"a\"\n";
        assert!(toml::from_str::<Config>(server).is_ok());
        let pin = format!("{server}contrcat = \"abc\"");
        for text in ["engagment = \"a\"", "[modes]\norchestarte = false", &pin] {
            let told = toml::from_str::<Config>(text).unwrap_err().to_string();
            assert!(told.contains("unknown field"), "{told}");
        }
    }

    #[test]
    fn relative_paths_follow_the_file_and_not_the_current_folder() {
        let _g = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("weapon-settle-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("scanner")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let file = dir.join("weapon.toml");
        let text = "root = '.'\nengagement = 'letter.toml'\n\
            [[federation]]\nname = 'm'\nurl = 'u'\nsources = ['scanner', '~']\n\
            [[library]]\nname = 'l'\npath = 'l.wasm'\nsha256 = ''\n\
            entry = 'ask'\nalloc = 'a'\nfree = 'f'\n";
        std::fs::write(&file, text).unwrap();
        let cfg = Config::load(Some(&file)).unwrap();
        let sources = [dir.join("scanner"), home_dir().canonicalize().unwrap()];
        assert_eq!(cfg.federation[0].sources, sources);
        assert_eq!(
            (&cfg.engagement, &cfg.base),
            (&dir.join("letter.toml"), &dir)
        );
        assert_eq!(cfg.audit_log, dir.join(".weapon/audit.jsonl"));
        assert_eq!(cfg.libraries[0].path, dir.join("l.wasm"));
        assert!(cfg.has_root().is_ok());
        // A link to the file elsewhere means the same file.
        #[cfg(unix)]
        {
            std::fs::create_dir_all(dir.join("etc")).unwrap();
            let link = dir.join("etc/w.toml");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert_eq!(Config::load(Some(&link)).unwrap().base, dir);
        }
        // A source that is not there would close nothing.
        for gone in ["gone", "gone/../scanner", ""] {
            let text = format!("[[federation]]\nname = 'm'\nurl = 'u'\nsources = ['{gone}']");
            std::fs::write(&file, text).unwrap();
            let why = Config::load(Some(&file)).unwrap_err().to_string();
            assert!(why.contains("would close nothing"), "{why}");
        }
        // An empty setting stays empty, and without a file nothing moves.
        std::fs::write(&file, "root = 'gone'").unwrap();
        let cfg = Config::load(Some(&file)).unwrap();
        assert_eq!(cfg.engagement, PathBuf::new());
        assert!(cfg.has_root().unwrap_err().contains("--root"));
        let cfg = Config::load(None).unwrap();
        assert_eq!(cfg.audit_log, PathBuf::from(".weapon/audit.jsonl"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_address_with_a_password_is_refused_and_not_repeated() {
        let _g = ENV_LOCK.lock().unwrap();
        let file = std::env::temp_dir().join(format!("weapon-url-{}.toml", std::process::id()));
        let read = |url: &str| {
            let text = format!("[[federation]]\nname = 'm'\nurl = '{url}'\n");
            std::fs::write(&file, text).unwrap();
            Config::load(Some(&file)).map_err(|e| e.to_string())
        };
        for url in [
            "http://user:pw9@127.0.0.1:1/mcp",
            "http://pw9@127.0.0.1/mcp",
            "http://:pw9@127.0.0.1?x",
            "user:pw9@127.0.0.1",
        ] {
            let why = read(url).unwrap_err();
            assert!(why.contains("server m"), "{why}");
            assert!(why.contains("token_env"), "{why}");
            assert!(!why.contains("pw9"), "{why}");
        }
        for url in [
            "http://127.0.0.1:1/a@b",
            "http://a.example?u=a@b",
            "local:x",
        ] {
            assert_eq!(read(url).unwrap().federation[0].url, url);
        }
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn an_entry_names_one_way_to_its_server_and_nothing_of_the_other() {
        let _g = ENV_LOCK.lock().unwrap();
        let file = std::env::temp_dir().join(format!("weapon-ways-{}.toml", std::process::id()));
        let read = |lines: &str| {
            let text = format!(
                "[[federation]]\nname = 'm'\n{lines}\n\
                 [[federation]]\nname = 'n'\nurl = 'u'\ntoken_env = 'N_TOKEN'\n\
                 [[federation]]\nname = 'o'\ncommand = ['o']\nsecret_env = ['OTHERS']\n"
            );
            std::fs::write(&file, text).unwrap();
            Config::load(Some(&file)).map_err(|e| e.to_string())
        };
        for (lines, wanted) in [
            ("", "no `url` and no `command`"),
            ("url = 'u'\ncommand = ['c']", "both `url` and `command`"),
            ("url = 'u'\nfolder = 'f'", "are for a `command`"),
            ("url = 'u'\npass_env = ['A']", "are for a `command`"),
            ("url = 'u'\nsecret_env = ['A']", "are for a `command`"),
            ("command = ['']", "the program, is empty"),
            (
                "command = ['c']\ntoken_env = 'T'",
                "in `secret_env`, and not",
            ),
            ("command = ['c']\npass_env = ['']", "else than a variable"),
            (
                "command = ['c']\npass_env = ['A=b']",
                "else than a variable",
            ),
            (
                "command = ['c']\npass_env = ['WEAPON_LOCAL_TOKEN']",
                "no program gets it",
            ),
            (
                "command = ['c']\npass_env = ['A', 'WEAPON_EXEC_TOKEN']",
                "no program gets it",
            ),
            (
                "command = ['c']\npass_env = ['N_TOKEN']",
                "no program gets it",
            ),
            (
                "command = ['c']\nsecret_env = ['N_TOKEN']",
                "no program gets it",
            ),
            (
                "command = ['c']\nsecret_env = ['WEAPON_EXEC_TOKEN']",
                "no program gets it",
            ),
            (
                "command = ['c']\npass_env = ['o_token']",
                "looks like a secret",
            ),
            (
                "command = ['c']\npass_env = ['MY_API_KEY']",
                "looks like a secret",
            ),
            (
                "command = ['c']\nsecret_env = ['A']\npass_env = ['A']",
                "looks like a secret",
            ),
            ("command = ['c']\nsecret_env = ['OTHERS']", "another server"),
            ("command = ['c']\npass_env = ['OTHERS']", "another server"),
            ("command = 'c --serve'", "invalid type: string"),
        ] {
            let why = read(lines).unwrap_err();
            assert!(why.contains(wanted), "{lines}: {why}");
        }
        let folder = file.parent().unwrap().canonicalize().unwrap();
        let entry = |lines: &str| read(lines).unwrap().federation.remove(0);
        let lines =
            "command = ['c', '--key=s3cret', 'b']\npass_env = ['A']\nsecret_env = ['B_KEY']";
        let one = entry(lines);
        // Nothing else that weapon starts gets a secret of the program.
        let secrets = read(lines).unwrap().secrets();
        assert!(["B_KEY", "OTHERS", "N_TOKEN"]
            .iter()
            .all(|n| secrets.contains(&n.to_string())));
        assert!(!secrets.contains(&"A".into()));
        assert_eq!((&*one.command[0], &one.folder), ("c", &folder.join("")));
        // Whoever is shown the configuration learns that it is a program, and nothing of it.
        let shown = json!(one);
        assert_eq!(shown["command"], true);
        for name in ["folder", "pass_env", "secret_env"] {
            assert!(shown.get(name).is_none(), "{shown}");
        }
        assert!(json!(RemoteMcp::default()).get("command").is_none());
        let own = entry("command = ['bin/c', '~/x']\nfolder = 'f'");
        let program = folder.join("bin/c").display().to_string();
        assert_eq!(own.command, [program, "~/x".into()]);
        assert_eq!(own.folder, folder.join("f"));
        let home = entry("command = ['~/c']").command.remove(0);
        assert_eq!(PathBuf::from(home), home_dir().join("c"));
        std::fs::remove_file(file).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_planted_in_the_tree_does_not_lead_the_log_away() {
        use std::os::unix::fs::symlink;
        let top = std::env::temp_dir().join(format!("weapon-planted-{}", std::process::id()));
        for dir in ["tree/own", "conf/logs", "loot"] {
            std::fs::create_dir_all(top.join(dir)).unwrap();
        }
        let top = top.canonicalize().unwrap();
        symlink(top.join("loot"), top.join("tree/.weapon")).unwrap();
        symlink(top.join("loot/victim"), top.join("tree/own/audit.jsonl")).unwrap();
        symlink(top.join("tree"), top.join("way")).unwrap();
        let stays = |base: &str, log: PathBuf| {
            let cfg = Config {
                root: top.join("tree"),
                base: if base.is_empty() {
                    PathBuf::new()
                } else {
                    top.join(base)
                },
                audit_log: log,
                ..Config::default()
            };
            cfg.log_stays()
        };
        for (base, log) in [
            ("conf", "tree/.weapon/audit.jsonl"),
            ("tree", "tree/.weapon/audit.jsonl"),
            ("", "way/.weapon/audit.jsonl"),
            ("way", "way/.weapon/audit.jsonl"),
            ("conf", "tree/own/audit.jsonl"),
        ] {
            let why = stays(base, top.join(log)).unwrap_err();
            assert!(why.contains("through the link"), "{why}");
        }
        for (base, log) in [
            ("conf", "conf/logs/audit.jsonl"),
            ("way", "way/new/audit.jsonl"),
        ] {
            stays(base, top.join(log)).unwrap();
        }
        // The operator's own link leads into the tree, and a planted one out of it.
        symlink(top.join("tree/.weapon"), top.join("conf/mine")).unwrap();
        assert!(stays("", top.join("conf/mine/audit.jsonl")).is_err());
        // A circle ends, and `..` is read after the link before it.
        symlink(top.join("conf/b"), top.join("conf/b")).unwrap();
        assert_eq!(follow(&top.join("conf/b")).0.len(), 40);
        let (links, end) = follow(&top.join("way/../conf/logs"));
        assert_eq!(
            (links.len(), end),
            (1, top.canonicalize().unwrap().join("conf/logs"))
        );
        // A relative log lies in the current folder.
        let link = PathBuf::from(format!("linked-log-{}", std::process::id()));
        symlink(top.join("loot"), &link).unwrap();
        let near = stays("", link.join("audit.jsonl"));
        std::fs::remove_file(&link).unwrap();
        assert!(near.is_err());
        stays("", ".weapon/audit.jsonl".into()).unwrap();
        std::fs::remove_dir_all(&top).unwrap();
    }

    #[test]
    fn exec_needs_token() {
        let mut cfg = Config::default();
        cfg.modes.exec = true;
        assert!(!cfg.exec_allowed());
        cfg.exec_token = "secret".into();
        assert!(cfg.exec_allowed());
    }

    // Env mutation is process-global; serialize the tests that touch it.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn env_overrides_apply() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::set_var("WEAPON_ROOT", "/tmp/wr");
        std::env::set_var("WEAPON_BIND", "0.0.0.0:9");
        std::env::set_var("WEAPON_MODULES_DIR", "mods");
        std::env::set_var("WEAPON_EXEC", "yes");
        std::env::set_var("WEAPON_EXEC_TOKEN", "tok");
        std::env::set_var("WEAPON_ELEVATED", "1");
        std::env::set_var("WEAPON_LOCAL_TOKEN", "door");
        std::env::set_var("WEAPON_MAX_DEPTH", "7");
        std::env::set_var("WEAPON_LIVE_ORIGINS", "https://a.example https://b.example");
        let mut cfg = Config::default();
        cfg.apply_env().unwrap();
        assert_eq!(cfg.root, PathBuf::from("/tmp/wr"));
        assert_eq!(cfg.live_origins, ["https://a.example", "https://b.example"]);
        assert_eq!(cfg.bind, "0.0.0.0:9");
        assert_eq!(cfg.modules_dir, PathBuf::from("mods"));
        assert!(cfg.modes.exec);
        assert_eq!(cfg.exec_token.reveal(), "tok");
        assert!(cfg.modes.elevated);
        assert_eq!(cfg.local_token.reveal(), "door");
        assert_eq!(cfg.max_depth, 7);
        assert!(cfg.exec_allowed());
        for k in [
            "WEAPON_ROOT",
            "WEAPON_BIND",
            "WEAPON_MODULES_DIR",
            "WEAPON_EXEC",
            "WEAPON_EXEC_TOKEN",
            "WEAPON_ELEVATED",
            "WEAPON_LOCAL_TOKEN",
            "WEAPON_MAX_DEPTH",
            "WEAPON_LIVE_ORIGINS",
        ] {
            std::env::remove_var(k);
        }
    }

    #[test]
    fn env_flag_variants() {
        let _g = ENV_LOCK.lock().unwrap();
        for v in ["1", "true", "yes", "on"] {
            std::env::set_var("WEAPON_FLAG_TEST", v);
            assert_eq!(env_flag("WEAPON_FLAG_TEST"), Ok(true), "{v}");
        }
        for v in ["", "0", "false", "no", "off"] {
            std::env::set_var("WEAPON_FLAG_TEST", v);
            assert_eq!(env_flag("WEAPON_FLAG_TEST"), Ok(false), "{v}");
        }
        std::env::remove_var("WEAPON_FLAG_TEST");
        assert_eq!(env_flag("WEAPON_FLAG_TEST"), Ok(false));
    }

    #[test]
    fn a_principal_gets_the_token_of_its_variable() {
        let _g = ENV_LOCK.lock().unwrap();
        // A person without a variable, one whose variable is not set, and one who can show a token.
        let named = ["", "WEAPON_TEST_NOBODY", "WEAPON_TEST_ANN"].map(|name| {
            format!("[[principal]]\nid = 'a'\nkind = 'person'\ntoken_env = '{name}'\n")
        });
        let mut cfg: Config = toml::from_str(&named.concat()).unwrap();
        std::env::set_var("WEAPON_TEST_ANN", "token-of-ann");
        let read = cfg.apply_env();
        std::env::remove_var("WEAPON_TEST_ANN");
        read.unwrap();
        let shown: Vec<_> = cfg.principals.iter().map(|p| p.token.reveal()).collect();
        assert_eq!(shown, ["", "", "token-of-ann"]);
    }

    /// The secret of an application goes only where Microsoft takes it, and into no other program.
    #[test]
    fn a_manager_that_does_not_fit_stops_weapon() {
        let whole = |more: &str| {
            format!("[[manager]]\nname = 'edr'\nkind = 'defender'\ntenant = 'a-tenant'\nclient_id = 'an-app'\nsecret_env = 'EDR'\n{more}\n")
        };
        let read = |text: String| {
            let mut cfg: Config = toml::from_str(&text).unwrap();
            cfg.settle(Path::new("/")).map(|()| cfg)
        };
        let cfg = read(whole("")).unwrap();
        assert!(cfg.managers[0].allow.is_empty() && !cfg.managers[0].is_simulated());
        assert!(cfg.secrets().contains(&"EDR".to_string()));
        assert!(read(whole("api = 'http://127.0.0.1:8123'"))
            .unwrap()
            .managers[0]
            .is_simulated());
        for (text, why) in [
            (whole("").replace("'edr'", "'two words'"), "needs a `name`"),
            (
                whole("").replace("a-tenant", "a/../b"),
                "needs the `tenant`",
            ),
            (whole("").replace("'an-app'", "''"), "and the `client_id`"),
            (whole("").replace("'EDR'", "''"), "needs `secret_env`"),
            (
                whole("api = 'https://api.security.microsoft.com.example.com'"),
                "does not name",
            ),
            (
                whole("api = 'http://127.0.0.1:8123@example.com'"),
                "does not name",
            ),
            (whole("allow = ['end_process']"), "needs `script`"),
            (whole("").repeat(2), "two managers are named"),
            (whole("").replace("'EDR'", "'WEAPON_TOKEN'"), "another use"),
            (
                whole("") + "[[principal]]\nid = 'a'\nkind = 'person'\ntoken_env = 'EDR'\n",
                "another use",
            ),
            (
                whole("")
                    + "[[federation]]\nname = 'x'\nurl = 'http://127.0.0.1:1'\ntoken_env = 'EDR'\n",
                "another use",
            ),
        ] {
            let told = read(text).unwrap_err();
            assert!(told.contains(why), "{told}");
        }
    }

    /// A switch in another spelling opens nothing, and nobody is left to believe that it did. The
    /// value is not repeated: it can be a token in the wrong variable.
    #[test]
    fn a_variable_that_cannot_be_read_is_named_and_its_value_is_not() {
        let _g = ENV_LOCK.lock().unwrap();
        let read = |key: &str, value: &std::ffi::OsStr| {
            std::env::set_var(key, value);
            let read = Config::load(None).map_err(|e| e.to_string());
            std::env::remove_var(key);
            read.unwrap_err()
        };
        for key in ["WEAPON_EXEC", "WEAPON_ELEVATED"] {
            for value in ["TRUE", "On", "s3cret"] {
                let why = read(key, value.as_ref());
                let wanted = format!("{key} cannot be read; it takes 1, true, yes or on, in small letters, to turn the mode on, and 0, false, no or off to leave it as the configuration has it");
                assert_eq!(why, wanted);
            }
        }
        for value in ["abc", "-1", ""] {
            assert_eq!(
                read("WEAPON_MAX_DEPTH", value.as_ref()),
                "WEAPON_MAX_DEPTH cannot be read; it takes a whole number, such as 4"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let odd = std::ffi::OsStr::from_bytes(b"s3cret\xff");
            for key in [
                "WEAPON_BIND",
                "WEAPON_EXEC",
                "WEAPON_EXEC_TOKEN",
                "WEAPON_ELEVATED",
                "WEAPON_LOCAL_TOKEN",
                "WEAPON_LIVE_ORIGINS",
                "WEAPON_MAX_DEPTH",
            ] {
                let wanted = format!("{key} cannot be read; it takes text in UTF-8");
                assert_eq!(read(key, odd), wanted);
            }
            // A token that is dropped without a word would leave the work without a name.
            let ann = "[[principal]]\nid = 'a'\nkind = 'person'\ntoken_env = 'WEAPON_TEST_ODD'\n";
            let mut cfg: Config = toml::from_str(ann).unwrap();
            std::env::set_var("WEAPON_TEST_ODD", odd);
            let why = cfg.apply_env();
            std::env::remove_var("WEAPON_TEST_ODD");
            let wanted = "WEAPON_TEST_ODD cannot be read; it takes text in UTF-8";
            assert_eq!(why, Err(wanted.into()));
            std::env::set_var("WEAPON_TOKEN", odd);
            let why = cfg.myself();
            std::env::remove_var("WEAPON_TOKEN");
            assert_eq!(
                why,
                Err("WEAPON_TOKEN cannot be read; it takes text in UTF-8".into())
            );
        }
    }

    #[test]
    fn a_named_file_that_cannot_be_read_is_an_error() {
        let _g = ENV_LOCK.lock().unwrap();
        let missing = Path::new("/nonexistent/weapon.toml");
        let why = Config::load(Some(missing)).unwrap_err().to_string();
        assert!(why.starts_with("/nonexistent/weapon.toml: "), "{why}");
        let bad = std::env::temp_dir().join(format!("weapon-bad-{}.toml", std::process::id()));
        std::fs::write(&bad, "root = 1").unwrap();
        let why = Config::load(Some(&bad)).unwrap_err().to_string();
        std::fs::remove_file(&bad).unwrap();
        assert!(why.starts_with(&bad.display().to_string()), "{why}");
        assert!(Config::load(None).unwrap().modes.orchestrate);
    }

    #[test]
    fn an_older_table_is_refused_with_what_to_add() {
        let file = std::env::temp_dir().join(format!("weapon-older-{}.toml", std::process::id()));
        let example = include_str!("../../../weapon.example.toml");
        let older = example.replace("\npresence = ", "\n# ");
        assert_ne!(older, example);
        std::fs::write(&file, older).unwrap();
        let why = Config::load(Some(&file)).unwrap_err().to_string();
        assert!(why.contains("[federation.scan.records]"), "{why}");
        let wanted = "missing field `presence`; add it as weapon.example.toml has it";
        assert!(why.ends_with(wanted), "{why}");
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn load_reads_toml_file() {
        let _g = ENV_LOCK.lock().unwrap();
        let p = std::env::temp_dir().join(format!("weapon-cfg-{}.toml", std::process::id()));
        std::fs::write(
            &p,
            "root = \"~/work\"\nbind = \"127.0.0.1:1234\"\n[modes]\nexec = true\n",
        )
        .unwrap();
        let cfg = Config::load(Some(&p)).unwrap();
        assert_eq!(cfg.bind, "127.0.0.1:1234");
        assert!(cfg.modes.exec);
        assert_eq!(cfg.root, home_dir().join("work"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn a_file_that_cannot_be_read_names_the_line_and_does_not_quote_it() {
        let _g = ENV_LOCK.lock().unwrap();
        let p = std::env::temp_dir().join(format!("weapon-bad-{}.toml", std::process::id()));
        std::fs::write(&p, "bind = '127.0.0.1:1'\nexec_token = 'secret\n").unwrap();
        let why = Config::load(Some(&p)).unwrap_err().to_string();
        assert!(why.contains("line 2: ") && !why.contains("secret"), "{why}");
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn home_dir_uses_env() {
        let _g = ENV_LOCK.lock().unwrap();
        let saved_home = std::env::var_os("HOME");
        let saved_profile = std::env::var_os("USERPROFILE");
        std::env::set_var("HOME", "/srv/weaponeer");
        assert_eq!(home_dir(), PathBuf::from("/srv/weaponeer"));
        assert_eq!(
            expand_tilde(Path::new("~")),
            PathBuf::from("/srv/weaponeer")
        );
        // Fallback when neither variable is set.
        std::env::remove_var("HOME");
        std::env::remove_var("USERPROFILE");
        assert_eq!(home_dir(), PathBuf::from("."));
        for (key, saved) in [("HOME", saved_home), ("USERPROFILE", saved_profile)] {
            saved.into_iter().for_each(|v| std::env::set_var(key, v));
        }
    }

    #[test]
    fn a_page_learns_every_place_from_the_table_and_null_for_the_rest() {
        let mut scan: ScanTools =
            toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap();
        let place = |f: &str| (f.to_string(), json!(format!("/{f}")));
        let all = |names: &[&str]| -> Map<_, _> { names.iter().map(|n| place(n)).collect() };
        let mut told = json!({
            "kinds": { "record": "record", "state": "state", "progress": "progress" },
            "record": all(&["ip", "port", "proto", "status", "service", "banner"]),
            "open": ["open", "up"], "unanswered": [], "state": "/state", "reason": "/reason", "partial": "/partial",
            "progress": all(&["percent", "sent", "total", "found"]),
        });
        told["record"]["ports"] = Value::Null;
        assert_eq!(scan.places(), told);
        let nmap: ScanTools =
            toml::from_str(include_str!("../../../federation/nmap.toml")).unwrap();
        let silent = nmap.places();
        assert_eq!(
            (&silent["record"]["ports"], &silent["unanswered"]),
            (&json!("/ports"), &json!(["filtered"]))
        );
        (scan.events, scan.records) = (None, None);
        let none = scan.places();
        assert_eq!(none["kinds"]["record"], Value::Null);
        assert_eq!(
            (&none["record"]["ip"], &none["open"]),
            (&Value::Null, &Value::Null)
        );
        assert!(none["progress"]
            .as_object()
            .unwrap()
            .values()
            .all(Value::is_null));
    }

    #[test]
    fn a_tool_that_changes_a_server_needs_the_operators_word() {
        let mut cfg: Config = toml::from_str(include_str!("../../../weapon.example.toml")).unwrap();
        let why = cfg.may_change("masscan", "halt").unwrap_err();
        assert!(why.contains("adds \"halt\" to `allow`"), "{why}");
        for entry in &mut cfg.federation {
            entry.allow = vec!["halt".into()];
        }
        assert_eq!(cfg.may_change("masscan", "halt"), Ok(()));
        assert!(cfg.may_change("nobody", "halt").is_err());
        cfg.modes.orchestrate = false;
        assert!(cfg
            .may_change("masscan", "halt")
            .unwrap_err()
            .contains("orchestrate"));
    }

    #[test]
    fn the_example_states_the_default_bounds_of_a_script() {
        let text = include_str!("../../../weapon.example.toml");
        assert!(text.contains("\n[script]\nseconds = "));
        let cfg: Config = toml::from_str(text).unwrap();
        assert_eq!(json!(cfg.script), json!(ScriptLimits::default()));
    }

    #[test]
    fn the_only_scanner_need_not_be_named() {
        let text = include_str!("../../../weapon.example.toml");
        let mut cfg: Config = toml::from_str(text).unwrap();
        assert_eq!(cfg.only_scanner(), Ok("masscan"));
        let copied: ScanTools =
            toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap();
        let own = cfg.job_records("masscan").unwrap().0;
        assert_eq!(format!("{own:?}"), format!("{copied:?}"));
        // The groups stand in the example as a comment: their lines are the file's own.
        let groups = include_str!("../../../federation/algoglyph.toml").lines();
        for line in groups.filter(|l| l.contains(" = ")) {
            assert!(text.contains(&format!("\n# {line}\n")), "{line}");
        }
        cfg.federation.extend(cfg.federation.clone());
        assert!(cfg.only_scanner().is_err());
        assert!(cfg.job_events("waveglass").is_err());
    }

    #[test]
    fn the_steps_of_a_flow_are_other_scanners() {
        let text = include_str!("../../../weapon.example.toml");
        let mut cfg: Config = toml::from_str(text).unwrap();
        let masscan = cfg.federation.iter().find(|r| r.name == "masscan").unwrap();
        let mut nmap = masscan.clone();
        (nmap.name, nmap.url) = ("nmap".into(), "local:nmap".into());
        let step = |name: &str| Step {
            scanner: name.into(),
            ports: None,
        };
        let mut flow = nmap.clone();
        (flow.name, flow.url) = ("look".into(), FLOW.into());
        flow.steps = vec![step("masscan"), step("nmap")];
        cfg.federation.extend([nmap, flow.clone()]);
        assert_eq!(cfg.steps_fit(&flow), Ok(()));
        for (steps, wanted) in [
            (vec!["masscan"], "two `steps` or more"),
            (vec!["masscan", "look"], "`look` is no scanner"),
            (vec!["masscan", "none"], "`none` is no scanner"),
            (vec!["nmap", "nmap"], "one of them runs at a time"),
        ] {
            flow.steps = steps.into_iter().map(step).collect();
            assert!(cfg.steps_fit(&flow).unwrap_err().contains(wanted));
        }
        flow.steps = ["masscan", "nmap"].map(step).into();
        let first = |cfg: &mut Config, command: &[&str]| {
            let entry = cfg.federation.iter_mut().find(|r| r.name == "masscan");
            entry.unwrap().command = command.iter().map(|w| w.to_string()).collect();
        };
        first(&mut cfg, &["scanner"]);
        let why = cfg.steps_fit(&flow).unwrap_err();
        assert!(why.contains("nobody but the flow could stop"), "{why}");
        first(&mut cfg, &[]);
        cfg.federation.last_mut().unwrap().steps.clear();
        cfg.federation.iter_mut().for_each(|r| r.sources.clear());
        let why = cfg.settle(Path::new("")).unwrap_err();
        assert!(why.starts_with("the flow `look`"), "{why}");
    }
}
