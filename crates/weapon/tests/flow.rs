//! Flows from outside: the built program, with scanners that this test plays. Nothing is sent
//! anywhere.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::Ipv4Range;

mod common;
use common::{serving, ANY};

/// A job of a scanner that is played.
#[derive(Clone, Default)]
struct Job {
    asked: Value,
    records: Vec<Value>,
    state: &'static str,
}

/// What the scanners do, by the test's word.
#[derive(Default)]
struct Play {
    /// The jobs of each scanner, in the order of their starts.
    jobs: BTreeMap<String, Vec<Job>>,
    /// A job of such a scanner ends as soon as it is started, and all its hosts are open.
    quick: Vec<&'static str>,
    /// The scanners that answer nothing any more.
    dead: Vec<&'static str>,
    /// Whether a job that is told to stop goes on.
    deaf: bool,
    /// The scanners that take a request and do not answer.
    silent: Vec<&'static str>,
    /// The jobs that were told to stop, each time.
    told: Vec<String>,
    /// Whether a start gets no answer.
    mute: bool,
    /// Whether a list of jobs is refused.
    listless: bool,
    /// Whether a start takes no label, and a list shows none.
    nameless: bool,
    /// Whether a list shows no label, though a start takes one.
    hides: bool,
    /// How often a list of jobs is still empty.
    lags: usize,
    /// How long a start is on its way to the scanner.
    delay: Duration,
    /// How many records the end of a job tells too many.
    lost: usize,
    /// How many plans are answered. The others wait.
    plans: Option<usize>,
    /// How many plans wait.
    hung: usize,
    /// At each start, its scanner and the rates of all jobs that run then, taken together. Between two
    /// starts that sum can only fall.
    rates: Vec<(String, u64)>,
}

fn record(ip: &str, port: u16) -> Value {
    json!({ "ip": ip, "port": port, "proto": "tcp", "status": "open", "service": "", "banner": "" })
}

/// The first address of each range of a batch, and the last.
fn ends(ranges: &Value) -> Vec<String> {
    let texts = ranges.as_array().unwrap().iter();
    let ends = texts.flat_map(|r| {
        r.as_str()
            .unwrap()
            .split('-')
            .map(String::from)
            .collect::<Vec<_>>()
    });
    ends.collect()
}

impl Play {
    fn call(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
        let (scanner, tool) = tool.split_once('_').unwrap();
        let quick = self.quick.contains(&scanner);
        let (deaf, lost, nameless) = (self.deaf, self.lost, self.nameless || self.hides);
        if tool == "jobs_list" && self.listless {
            return Err("no list today".into());
        }
        if tool == "jobs_list" && self.lags > 0 {
            self.lags -= 1;
            return Ok(json!({ "jobs": [], "next": null }));
        }
        if tool == "jobs_cancel" {
            self.told.push(args["job"].as_str().unwrap().into());
        }
        let jobs = self.jobs.entry(scanner.into()).or_default();
        let number = args["job"]
            .as_str()
            .and_then(|id| id.rsplit('-').next()?.parse::<usize>().ok());
        let told = |n: usize, job: &Job| {
            json!({ "id": format!("{scanner}-{n}"), "state": job.state, "created": n,
                "partial": job.state != "succeeded", "label": if nameless { &Value::Null } else { &job.asked["label"] },
                "records": job.records.len() + lost, "plan": plan(&job.asked) })
        };
        match tool {
            "scan_plan" => return Ok(plan(args)),
            "scan_start" => {
                let open = ends(&args["range"]).into_iter().map(|ip| record(&ip, 22));
                jobs.push(match quick {
                    true => Job {
                        asked: args.clone(),
                        records: open.collect(),
                        state: "succeeded",
                    },
                    false => Job {
                        asked: args.clone(),
                        records: vec![],
                        state: "running",
                    },
                });
                let running = self
                    .jobs
                    .values()
                    .flatten()
                    .filter(|j| j.state == "running");
                // A job of somebody else has no rate here.
                let sum = running.filter_map(|j| j.asked["rate"].as_u64()).sum();
                self.rates.push((scanner.into(), sum));
                let jobs = &self.jobs[scanner];
                if self.mute {
                    return Err("the answer was lost".into());
                }
                return Ok(told(jobs.len() - 1, &jobs[jobs.len() - 1]));
            }
            "jobs_list" => {
                let all: Vec<_> = jobs
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(n, job)| told(n, job))
                    .collect();
                return Ok(json!({ "jobs": all, "next": null }));
            }
            _ => {}
        }
        let n = number.ok_or("no job is named")?;
        let job = jobs.get_mut(n).ok_or("no such job")?;
        match tool {
            "jobs_cancel" => {
                if job.state == "running" && !deaf {
                    job.state = "cancelled";
                }
                Ok(told(n, job))
            }
            "jobs_get" => Ok(told(n, job)),
            "jobs_events" => {
                let after = args["after"].as_u64().unwrap() as usize;
                let events: Vec<_> = job
                    .records
                    .iter()
                    .skip(after)
                    .map(|r| json!({ "type": "record", "data": r }))
                    .collect();
                Ok(
                    json!({ "events": events, "cursor": job.records.len().max(after), "missed": 0,
                    "finished": job.state != "running" }),
                )
            }
            "jobs_results" => {
                let offset = args["offset"].as_u64().unwrap() as usize;
                // Small pages, so that more than one is read.
                let some: Vec<_> = job.records.iter().skip(offset).take(2).cloned().collect();
                let end = offset + some.len();
                let next = (end < job.records.len()).then_some(end);
                Ok(
                    json!({ "records": some, "next": next, "total": job.records.len(),
                    "state": job.state }),
                )
            }
            _ => Err(format!("no tool {tool}")),
        }
    }
}

/// The ranges of a scan without what is excluded, as a scanner tells them.
fn cut(asked: &Value) -> Vec<String> {
    let read = |name: &str| -> Vec<Ipv4Range> {
        let texts = asked[name].as_array().into_iter().flatten();
        texts
            .map(|t| Ipv4Range::parse(t.as_str().unwrap()).unwrap())
            .collect()
    };
    let (ranges, excluded) = (read("range"), read("exclude"));
    let hosts = ranges.iter().flat_map(|r| r.start..=r.end);
    let hosts = hosts.filter(|h| !excluded.iter().any(|e| e.start <= *h && *h <= e.end));
    hosts.map(|h| Ipv4Addr::from(h).to_string()).collect()
}

fn plan(asked: &Value) -> Value {
    json!({ "ranges": cut(asked), "ports": asked["ports"], "rate": asked["rate"],
        "transmits": true, "fingerprint": "f", "refusal": null })
}

const TOOLS: [&str; 7] = [
    "scan_plan",
    "scan_start",
    "jobs_list",
    "jobs_get",
    "jobs_events",
    "jobs_results",
    "jobs_cancel",
];

fn published(scanner: &str, nameless: bool) -> Value {
    let names = [
        "range",
        "exclude",
        "ports",
        "rate",
        "deadline-seconds",
        "idempotency-key",
        "label",
        "job",
        "after",
        "limit",
        "wait-ms",
        "offset",
    ];
    let names = names.iter().filter(|name| !(nameless && **name == "label"));
    let properties: BTreeMap<_, _> = names.map(|n| (n, json!({}))).collect();
    let tools = TOOLS.iter().map(|tool| {
        json!({
            "name": format!("{scanner}_{tool}"), "description": tool,
            "inputSchema": { "type": "object", "properties": properties },
            "annotations": {
                "readOnlyHint": !matches!(*tool, "scan_start" | "jobs_cancel"),
                "destructiveHint": false, "openWorldHint": *tool == "scan_start",
            },
        })
    });
    json!({ "tools": tools.collect::<Vec<_>>() })
}

/// Answer one connection of an MCP client. The path names the scanner.
fn serve(stream: TcpStream, play: &Mutex<Play>) -> Option<()> {
    let mut from = BufReader::new(stream.try_clone().ok()?);
    let mut to = stream;
    loop {
        let (mut line, mut length) = (String::new(), 0);
        from.read_line(&mut line).ok().filter(|n| *n > 0)?;
        let scanner = line.split(['/', ' ']).nth(2)?.to_string();
        loop {
            let mut header = String::new();
            from.read_line(&mut header).ok()?;
            let header = header.trim().to_lowercase();
            if header.is_empty() {
                break;
            }
            if let Some(n) = header.strip_prefix("content-length:") {
                length = n.trim().parse().ok()?;
            }
        }
        let mut body = vec![0; length];
        from.read_exact(&mut body).ok()?;
        let asked: Value = serde_json::from_slice(&body).ok()?;
        while play.lock().unwrap().silent.contains(&scanner.as_str()) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let starts = asked["params"]["name"].as_str();
        if starts.is_some_and(|name| name.ends_with("scan_plan")) {
            let mut hangs = false;
            loop {
                let mut play = play.lock().unwrap();
                if play.plans != Some(0) {
                    play.plans = play.plans.map(|n| n - 1);
                    play.hung -= usize::from(hangs);
                    break;
                }
                play.hung += usize::from(!hangs);
                hangs = true;
                drop(play);
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        if starts.is_some_and(|name| name.ends_with("scan_start")) {
            let delay = play.lock().unwrap().delay;
            std::thread::sleep(delay);
        }
        let (params, mut play) = (&asked["params"], play.lock().unwrap());
        if play.dead.contains(&scanner.as_str()) {
            return None;
        }
        let result = match asked["method"].as_str()? {
            "tools/list" => published(&scanner, play.nameless),
            "tools/call" => match play.call(params["name"].as_str()?, &params["arguments"]) {
                Ok(told) => json!({ "structuredContent": told }),
                Err(why) => {
                    json!({ "isError": true, "content": [{ "type": "text", "text": why }] })
                }
            },
            _ => json!({ "protocolVersion": params["protocolVersion"], "capabilities": {},
                "serverInfo": { "name": scanner, "version": "0" } }),
        };
        drop(play);
        let body = json!({ "jsonrpc": "2.0", "id": asked["id"], "result": result }).to_string();
        let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length:";
        write!(to, "{head} {}\r\n\r\n{body}", body.len()).ok()?;
    }
}

/// A folder with a configuration of two scanners, `wide` and `deep`, and a flow of both.
struct Desk {
    dir: PathBuf,
    play: Arc<Mutex<Play>>,
}

impl Desk {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("weapon-flow-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let play: Arc<Mutex<Play>> = Arc::default();
        let played = play.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let play = played.clone();
                std::thread::spawn(move || serve(stream.unwrap(), &play));
            }
        });
        let desk = Self { dir, play };
        desk.write(
            "engagement.toml",
            "reference = 'letter'\ntargets = ['192.0.2.0/24']\n\
            exclude = ['192.0.2.9']\nports = '1-1000'\nrate = 1000\nseconds = 600\n\
            expires = '2999-01-01T00:00:00Z'",
        );
        let table = |tool: &str, text: &str| {
            let text = text.replace("masscan_", &format!("{tool}_"));
            // The table stands inside an entry, so its parts are named from there.
            text.replace("\n[", "\n[federation.scan.")
        };
        let masscan = include_str!("../../../federation/masscan.toml");
        // The second one also tells which ports gave no answer.
        let silent = "closed = [\"closed\"]\nunanswered = [\"filtered\"]\nports = \"/ports\"";
        let deep = masscan.replace("closed = [\"closed\"]", silent);
        let flow = include_str!("../../../federation/flow.toml");
        let mut text = String::from(
            "root = '.'\nengagement = 'engagement.toml'\naudit_log = 'audit.jsonl'\n[modes]\nelevated = true\n",
        );
        for (name, url, more, table) in [
            (
                "wide",
                format!("http://{at}/wide"),
                "",
                table("wide", masscan),
            ),
            (
                "deep",
                format!("http://{at}/deep"),
                "",
                table("deep", &deep),
            ),
            (
                "look",
                "local:flow".into(),
                "steps = [{ scanner = 'wide', ports = '22,80' }, { scanner = 'deep' }]\n",
                table("flow", flow),
            ),
        ] {
            let tool = if name == "look" { "flow" } else { name };
            text += &format!("[[federation]]\nname = '{name}'\nurl = '{url}'\nnew_tools = 'run'\ntimeout_seconds = 20\n\
                allow = ['{tool}_scan_start', '{tool}_jobs_cancel']\n{more}[federation.scan]\n{table}\n");
        }
        desk.write("weapon.toml", &text);
        desk
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.dir.join(file), text).unwrap();
    }

    fn change(&self, file: &str, from: &str, to: &str) {
        let text = std::fs::read_to_string(self.dir.join(file)).unwrap();
        assert!(text.contains(from), "{from}");
        self.write(file, &text.replace(from, to));
    }

    fn play(&self) -> MutexGuard<'_, Play> {
        self.play.lock().unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command
            .arg("--config")
            .arg(self.dir.join("weapon.toml"))
            .args(args);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    fn ask(&self, args: &[&str]) -> Result<Value, String> {
        let out = self.command(args).output().unwrap();
        match out.status.success() {
            true => Ok(serde_json::from_slice(&out.stdout).unwrap()),
            false => Err(String::from_utf8(out.stderr).unwrap()),
        }
    }

    /// Why a keeper refuses.
    fn kept(&self, args: &[&str]) -> String {
        let audit = Audit::new(self.dir.join("audit.jsonl"));
        weapon_flow::ask(self.command(args), &audit).unwrap_err()
    }

    fn scan(&self, action: Value) -> Result<String, String> {
        let told = self.ask(&["scan", "look", &action.to_string()])?;
        Ok(told["id"].as_str().unwrap().into())
    }

    /// A flow whose first slice found these hosts, so that both steps run.
    fn both(&self, found: &[u8]) -> String {
        let before = ["wide", "deep"].map(|scanner| self.jobs(scanner, 0).len());
        let id = self.scan(long()).unwrap();
        self.jobs("wide", before[0] + 1);
        let found = found.iter().map(|n| record(&ip(*n), 22)).collect();
        self.set("wide", before[0], found, "succeeded");
        self.jobs("deep", before[1] + 1);
        self.jobs("wide", before[0] + 2);
        until("all three jobs to be written down", || {
            let events = std::fs::read_to_string(self.events(&id)).unwrap();
            events.matches("\"began\"").count() == 3
        });
        id
    }

    fn events(&self, id: &str) -> PathBuf {
        let jobs = self.dir.join("audit.jsonl.jobs");
        jobs.join(id).join("events.jsonl")
    }

    /// Wait until the flow has written this down.
    fn wrote(&self, id: &str, text: &str) {
        let file = self.events(id);
        until(text, || {
            std::fs::read_to_string(&file).unwrap().contains(text)
        });
    }

    /// Kill the guard of a flow.
    fn unguard(&self) {
        let of_this = format!("--guarded.*{}.* scan -- look", self.dir.display());
        let mut kill = pkill();
        let killed = kill.args(["-KILL", "-f", "--", &of_this]).status();
        assert!(killed.unwrap().success());
    }

    /// Kill the process that keeps a flow, and its guard as well when both are meant.
    fn kill(&self, id: &str, both: bool) {
        if both {
            // The keeper notices that its guard is gone, so it stands still meanwhile.
            let keeper = id.rsplit('-').next().unwrap();
            let still = Command::new("/bin/kill").args(["-STOP", keeper]).status();
            assert!(still.unwrap().success());
            self.unguard();
        }
        let keeper = id.rsplit('-').next().unwrap();
        let killed = Command::new("/bin/kill").args(["-KILL", keeper]).status();
        assert!(killed.unwrap().success());
    }

    /// The jobs of a scanner once there are so many.
    fn jobs(&self, scanner: &str, many: usize) -> Vec<Job> {
        let now = || self.play().jobs.get(scanner).cloned().unwrap_or_default();
        until(&format!("{many} jobs of {scanner}"), || now().len() >= many);
        now()
    }

    fn set(&self, scanner: &str, job: usize, records: Vec<Value>, state: &'static str) {
        let mut play = self.play();
        let job = &mut play.jobs.get_mut(scanner).unwrap()[job];
        job.records.extend(records);
        job.state = state;
    }

    /// The flow once it is over.
    fn over(&self, id: &str) -> Value {
        let job = || {
            let jobs = self.ask(&["jobs", "look"]).unwrap()["jobs"].clone();
            let mine = jobs
                .as_array()
                .unwrap()
                .iter()
                .find(|j| j["id"] == *id)
                .cloned();
            mine.unwrap()
        };
        until("the end of the flow", || job()["state"] != "running");
        job()
    }

    /// Its last event, as the folder of the job keeps it.
    fn end(&self, id: &str) -> Value {
        let state = self.over(id);
        let text = std::fs::read(self.dir.join("audit.jsonl.jobs").join(id).join("end"));
        let end: Value = serde_json::from_slice(&text.unwrap_or_default()).unwrap_or_default();
        json!({ "state": state["state"], "end": end })
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        // Ends what a failed test left running.
        self.play.lock().unwrap_or_else(|e| e.into_inner()).dead = vec!["wide", "deep"];
        // Guards of flows that were killed would look for its scanners for minutes.
        let of_this = format!("--guarded.*{}.* scan -- look", self.dir.display());
        let _ = pkill().args(["-KILL", "-f", "--", &of_this]).status();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Told to read bytes: an argument of any process here may be no text, and it gives up on one.
fn pkill() -> Command {
    let mut pkill = Command::new("pkill");
    pkill.env("LC_ALL", "C");
    pkill
}

fn until(what: &str, done: impl Fn() -> bool) {
    within(40, what, done);
}

fn within(seconds: u64, what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(seconds),
            "waited for {what}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// So little for the first step that it is one job. Nothing else runs meanwhile.
fn action() -> Value {
    json!({ "targets": ["192.0.2.0/28"], "ports": "1-1000", "rate": 100, "seconds": 300 })
}

/// So much for the first step that it is three jobs: 120 addresses at the whole rate, then 60 and 75 at
/// half of it while the second step looks at a host.
fn long() -> Value {
    json!({ "targets": ["192.0.2.0/24"], "ports": "1-100", "rate": 4, "seconds": 600 })
}

/// The addresses that the jobs of a scanner were given, in order.
fn given(jobs: &[Job]) -> Vec<String> {
    jobs.iter().flat_map(|job| cut(&job.asked)).collect()
}

fn ip(last: u8) -> String {
    format!("192.0.2.{last}")
}

#[test]
fn a_host_is_looked_at_while_the_first_scanner_still_runs() {
    let desk = Desk::new("stream");
    let id = desk.scan(long()).unwrap();
    let wide = &desk.jobs("wide", 1)[0].asked;
    assert_eq!(
        (&wide["ports"], &wide["rate"]),
        (&json!("22,80"), &json!(4))
    );
    let first = json!(["192.0.2.0-192.0.2.8", "192.0.2.10-192.0.2.120"]);
    assert_eq!(wide["range"], first);
    // Two neighbours, one of them twice.
    let found = [2, 1, 2].map(|n| record(&ip(n), 22)).to_vec();
    desk.set("wide", 0, found, "succeeded");
    let deep = &desk.jobs("deep", 1)[0].asked;
    assert_eq!(deep["range"], json!(["192.0.2.1-192.0.2.2"]));
    assert_eq!(
        (&deep["ports"], &deep["rate"]),
        (&json!("1-100"), &json!(2))
    );
    assert_eq!(deep["exclude"], json!(["192.0.2.9"]));
    assert!(deep["deadline-seconds"].as_u64().unwrap() <= 600);
    let wide = &desk.jobs("wide", 2)[1];
    assert_eq!((wide.state, &wide.asked["rate"]), ("running", &json!(2)));
    // What is found meanwhile waits for the step to be idle, and then goes in one job.
    desk.set(
        "wide",
        1,
        vec![record(&ip(130), 80), record(&ip(140), 80)],
        "running",
    );
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(desk.jobs("deep", 1).len(), 1);
    let mut odd = record(&ip(1), 25);
    odd["status"] = "closed".into();
    desk.set("deep", 0, vec![record(&ip(1), 22), odd], "succeeded");
    let deep = &desk.jobs("deep", 2)[1].asked;
    assert_eq!(deep["range"], json!(["192.0.2.130", "192.0.2.140"]));
    desk.set("wide", 1, vec![], "succeeded");
    desk.jobs("wide", 3);
    desk.set("wide", 2, vec![], "succeeded");
    desk.set("deep", 1, vec![record(&ip(130), 80)], "succeeded");
    let end = desk.end(&id);
    assert_eq!(end["state"], "succeeded", "{end}");
    let steps = &end["end"]["steps"];
    assert_eq!(
        (&steps[0]["found"], &steps[1]["done"]),
        (&json!(4), &json!(4)),
        "{steps}"
    );
    // Every operation that reads a scanner reads a flow.
    let told = desk.ask(&["records", "look", &id]).unwrap();
    let ports: Vec<_> = told["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["port"].as_u64().unwrap(),
                r["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let wanted = [(22, "open"), (25, "closed"), (80, "open")].map(|(p, s)| (p, s.to_string()));
    assert_eq!(ports, wanted);
    let out = desk
        .command(&["events", "look", &id, "--follow"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    for kind in ["batch", "began", "step", "ended", "record", "state"] {
        assert!(text.contains(&format!("\"look.{kind}\"")), "{kind}: {text}");
    }
    assert!(text.contains(r#""scan":"deep-1""#), "{text}");
    let log = std::fs::read_to_string(desk.dir.join("audit.jsonl")).unwrap();
    // The flow, three jobs of the first scanner and two of the second.
    assert_eq!(log.matches("\"remote.emit\"").count(), 6);
    // The flow is the last to end, and its end names its beginning. So does that of each request.
    let all: Vec<Value> = log.lines().map(|l| l.parse().unwrap()).collect();
    let end = all.iter().find(|l| l["action"] == "flow.end").unwrap();
    let start = all.iter().find(|l| l["action"] == "flow.start").unwrap();
    assert_eq!(end["of"], hash_of(start), "{log}");
    let audit = weapon_core::audit::Audit::new(desk.dir.join("audit.jsonl"));
    let told = json!(audit.check(None, &|| true).unwrap());
    assert_eq!(
        (&told["state"], &told["open"]["count"]),
        (&json!("whole"), &json!(0)),
        "{told}"
    );
}

#[test]
fn a_step_without_work_lends_its_share() {
    let desk = Desk::new("lends");
    let id = desk.scan(action()).unwrap();
    assert_eq!(desk.jobs("wide", 1)[0].asked["rate"], 100);
    desk.set("wide", 0, vec![record(&ip(1), 22)], "running");
    // The whole rate is in use, so the host waits.
    desk.wrote(&id, r#""unanswered":0,"waiting":1"#);
    std::thread::sleep(Duration::from_millis(500));
    assert!(desk.jobs("deep", 0).is_empty());
    desk.set("wide", 0, vec![], "succeeded");
    assert_eq!(desk.jobs("deep", 1)[0].asked["rate"], 100);
    desk.set("deep", 0, vec![], "succeeded");
    assert_eq!(desk.end(&id)["state"], "succeeded");
}

/// A whole flow as its scanners see it, with jobs that end in an order that nobody planned.
#[test]
fn the_jobs_of_a_flow_never_have_more_than_its_rate_and_hold_every_address_once() {
    let desk = Desk::new("sum");
    let id = desk.scan(long()).unwrap();
    let over = desk.events(&id).with_file_name("end");
    let began = Instant::now();
    let mut seed = 7u64;
    while !over.exists() {
        assert!(
            began.elapsed() < Duration::from_secs(90),
            "{:?}",
            desk.play().rates
        );
        std::thread::sleep(Duration::from_millis(300));
        let mut play = desk.play();
        let all = play.jobs.iter_mut();
        let all = all.flat_map(|(scanner, jobs)| jobs.iter_mut().map(move |job| (scanner, job)));
        let mut running: Vec<_> = all.filter(|(_, job)| job.state == "running").collect();
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        // One of them ends, or none for now.
        let Some((scanner, job)) = running.get_mut((seed >> 33) as usize % 3) else {
            continue;
        };
        if *scanner == "wide" {
            let hosts = cut(&job.asked)
                .into_iter()
                .filter(|host| host.ends_with('5'));
            job.records = hosts.map(|host| record(&host, 22)).collect();
        }
        job.state = "succeeded";
    }
    assert_eq!(desk.end(&id)["state"], "succeeded");
    let (wide, deep) = (desk.jobs("wide", 3), desk.jobs("deep", 1));
    let whole = json!({ "range": ["192.0.2.0/24"], "exclude": [ip(9)] });
    assert_eq!(given(&wide), cut(&whole));
    let found = cut(&whole).into_iter().filter(|host| host.ends_with('5'));
    assert_eq!(given(&deep), found.collect::<Vec<_>>());
    let rates = desk.play().rates.clone();
    // A job that runs alone has all of it, two together have no more, and nobody has nothing.
    assert!(
        rates.iter().all(|(_, sum)| (2..=4).contains(sum)),
        "{rates:?}"
    );
    assert_eq!(rates[0], ("wide".into(), 4));
    let alone = |jobs: &[Job]| jobs.iter().any(|job| job.asked["rate"] == 4);
    assert!(alone(&wide) && alone(&deep), "{rates:?}");
    // The first host is looked at before the first step is done.
    let first = rates
        .iter()
        .position(|(scanner, _)| scanner == "deep")
        .unwrap();
    let last = rates
        .iter()
        .rposition(|(scanner, _)| scanner == "wide")
        .unwrap();
    assert!(first < last, "{rates:?}");
}

#[test]
fn a_host_that_had_no_time_gets_the_rate_that_is_lent_later() {
    let desk = Desk::new("later");
    let mut asked = long();
    // A host takes 50 seconds at the share of its step and 25 at the whole rate.
    asked["seconds"] = 52.into();
    let id = desk.scan(asked).unwrap();
    desk.jobs("wide", 1);
    std::thread::sleep(Duration::from_secs(4));
    desk.set("wide", 0, vec![record(&ip(1), 22)], "succeeded");
    desk.wrote(&id, TOO_SHORT);
    // What runs is not stopped for it.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(desk.jobs("wide", 2)[1].state, "running");
    desk.set("wide", 1, vec![], "succeeded");
    desk.jobs("wide", 3);
    assert!(desk.jobs("deep", 0).is_empty());
    desk.set("wide", 2, vec![], "succeeded");
    assert_eq!(desk.jobs("deep", 1)[0].asked["rate"], 4);
    desk.set("deep", 0, vec![], "succeeded");
    let end = desk.end(&id);
    assert_eq!(end["state"], "succeeded", "{end}");
    assert_eq!(end["end"]["steps"][1]["why"], Value::Null, "{end}");
}

const TOO_SHORT: &str = "too short for one more host";

#[test]
fn a_plan_tells_the_steps_and_starts_nothing() {
    let desk = Desk::new("plan");
    let asked = action().to_string();
    let plan = desk.ask(&["scan", "look", &asked, "--plan"]).unwrap();
    assert_eq!(plan["ports"], "22,80,1-1000", "{plan}");
    let refused = |change: Value, why: &str| {
        let mut asked = action();
        asked
            .as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        let told = desk
            .ask(&["scan", "look", &asked.to_string(), "--plan"])
            .unwrap_err();
        assert!(told.contains(why), "{told}");
    };
    refused(json!({ "rate": 1 }), "too low for 2 steps");
    refused(json!({ "ports": "80" }), "more than was asked for");
    refused(json!({ "targets": ["192.0.3.1"] }), "192.0.3");
    refused(json!({ "offline": true }), "without transmitting");
    // A flow does not start what it could not stop.
    desk.change(
        "weapon.toml",
        "'deep_scan_start', 'deep_jobs_cancel'",
        "'deep_scan_start'",
    );
    refused(json!({}), "`deep_jobs_cancel` is not in `allow`");
    assert!(desk.scan(action()).is_err());
    assert!(desk.play().jobs.values().all(Vec::is_empty));
}

#[test]
fn a_stop_ends_every_scanner_and_starts_no_other() {
    let desk = Desk::new("stop");
    let id = desk.both(&[1]);
    desk.set("wide", 1, vec![record(&ip(130), 22)], "running");
    desk.wrote(&id, r#""unanswered":0,"waiting":1"#);
    // One flow runs at a time.
    let why = desk.scan(action()).unwrap_err();
    assert!(why.contains("one runs at a time"), "{why}");
    desk.ask(&["stop", "look", &id]).unwrap();
    let end = desk.end(&id);
    assert_eq!(end["state"], "cancelled", "{end}");
    let why = end["end"]["why"].as_str().unwrap();
    assert!(
        why.contains("asked to")
            && why.contains("well: 1, given to no job: 1;")
            && why.contains("addresses of the range given to no job: 75"),
        "{why}"
    );
    assert_eq!(end["end"]["steps"][0]["not_scanned"], 75, "{end}");
    let states = |scanner: &str| -> Vec<_> {
        let jobs = desk.jobs(scanner, 1);
        jobs.iter().map(|job| job.state).collect()
    };
    assert_eq!(states("wide"), ["succeeded", "cancelled"]);
    assert_eq!(states("deep"), ["cancelled"]);
}

#[test]
fn a_flow_says_what_it_did_not_look_at() {
    let desk = Desk::new("failed");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    desk.set("wide", 0, vec![record(&ip(1), 22)], "succeeded");
    desk.jobs("deep", 1);
    desk.set("deep", 0, vec![], "failed");
    let end = desk.end(&id);
    assert_eq!(end["state"], "failed");
    assert!(
        end["end"]["why"]
            .as_str()
            .unwrap()
            .contains("well: 1, given to no job: 0"),
        "{end}"
    );
    // The first step did not end well, so what it did not find is not known.
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 2);
    desk.set("wide", 1, vec![], "failed");
    let end = desk.end(&id);
    assert!(
        end["end"]["why"]
            .as_str()
            .unwrap()
            .contains("wide did not end well"),
        "{end}"
    );
}

#[test]
fn an_engagement_that_was_changed_ends_the_flow() {
    let desk = Desk::new("changed");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    desk.change("engagement.toml", "'letter'", "'another letter'");
    desk.set("wide", 0, vec![record(&ip(1), 22)], "running");
    let end = desk.end(&id);
    assert!(
        end["end"]["why"].as_str().unwrap().contains("was changed"),
        "{end}"
    );
    assert!(desk.play().jobs["deep"].is_empty());
    assert_eq!(desk.jobs("wide", 1)[0].state, "cancelled");
}

#[test]
fn a_scanner_that_is_gone_or_leaves_records_out_is_a_failure() {
    for lost in [0, 3] {
        let desk = Desk::new(&format!("gone{lost}"));
        let id = desk.scan(action()).unwrap();
        desk.jobs("wide", 1);
        match lost {
            0 => desk.play().dead = vec!["wide"],
            _ => {
                desk.play().lost = lost;
                desk.set("wide", 0, vec![record(&ip(1), 22)], "succeeded");
            }
        }
        let end = desk.end(&id);
        assert_eq!(end["state"], "failed", "{end}");
        let why = end["end"]["why"].as_str().unwrap();
        assert_eq!(why.contains("may still run"), lost == 0, "{why}");
        assert!(
            why.contains(if lost == 0 {
                "wide"
            } else {
                "left out records"
            }),
            "{why}"
        );
    }
}

#[test]
fn a_flow_that_was_killed_holds_the_next_one_back_until_its_scans_are_ended() {
    let desk = Desk::new("killed");
    let id = desk.both(&[1]);
    let events = desk
        .dir
        .join("audit.jsonl.jobs")
        .join(&id)
        .join("events.jsonl");
    desk.kill(&id, true);
    assert_eq!(desk.over(&id)["state"], "lost");
    let why = desk.scan(action()).unwrap_err();
    assert!(
        why.contains(&id) && why.contains("weapon stop look"),
        "{why}"
    );
    // One that cannot be asked counts as one that sends.
    desk.play().dead = vec!["wide", "deep"];
    let why = desk.scan(action()).unwrap_err();
    assert!(!why.is_empty());
    desk.play().dead.clear();
    // The flow was killed before it heard the name of a job: it is found by its key.
    let text = std::fs::read_to_string(&events).unwrap();
    let unheard = text
        .lines()
        .filter(|l| !l.contains("\"began\""))
        .map(|l| format!("{l}\n"));
    std::fs::write(&events, unheard.collect::<String>()).unwrap();
    assert!(desk.scan(action()).unwrap_err().contains("still runs"));
    assert_eq!(
        desk.ask(&["stop", "look", &id]).unwrap()["state"],
        "cancelled"
    );
    for scanner in ["wide", "deep"] {
        assert_eq!(desk.jobs(scanner, 1).last().unwrap().state, "cancelled");
    }
    // One whose scan came to its end by itself holds nobody back either, and is not asked for again.
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 3);
    desk.wrote(&id, "\"began\"");
    desk.kill(&id, true);
    assert_eq!(desk.over(&id)["state"], "lost");
    desk.set("wide", 2, vec![], "succeeded");
    let next = desk.scan(action()).unwrap();
    assert!(desk.events(&id).with_file_name("settled").exists());
    // Its scans are known to be over, so a stop asks nobody.
    let told = desk.play().told.len();
    assert_eq!(
        desk.ask(&["stop", "look", &id]).unwrap()["state"],
        "cancelled"
    );
    assert_eq!(desk.play().told.len(), told);
    desk.ask(&["stop", "look", &next]).unwrap();
    desk.over(&next);
}

#[test]
fn the_time_of_a_flow_is_that_of_all_its_steps() {
    let desk = Desk::new("time");
    let mut asked = action();
    // A host takes 1000 ports, and the step has a rate of 50 for sure, so 20 seconds.
    asked["seconds"] = 19.into();
    let why = desk.scan(asked.clone()).unwrap_err();
    assert!(why.contains("deep could not look at one host"), "{why}");
    asked["seconds"] = 22.into();
    let id = desk.scan(asked).unwrap();
    desk.jobs("wide", 1);
    // With the whole rate it takes 10 seconds, and fewer are left.
    std::thread::sleep(Duration::from_secs(13));
    desk.set("wide", 0, vec![record(&ip(1), 22)], "succeeded");
    let end = desk.end(&id);
    assert_eq!(end["end"]["steps"][1]["not_scanned"], 1, "{end}");
    let why = end["end"]["why"].as_str().unwrap();
    assert!(
        why.contains("too short") && why.contains("well: 0, given to no job: 1"),
        "{why}"
    );
    let mut asked = action();
    (asked["seconds"], asked["ports"]) = (3.into(), "22,80".into());
    let id = desk.scan(asked).unwrap();
    let end = desk.end(&id);
    assert!(
        end["end"]["why"]
            .as_str()
            .unwrap()
            .contains("its time is over"),
        "{end}"
    );
    assert_eq!(desk.jobs("wide", 2)[1].state, "cancelled");
}

#[test]
fn a_flow_that_makes_no_sense_is_refused_with_the_configuration() {
    let desk = Desk::new("sense");
    let whole = std::fs::read_to_string(desk.dir.join("weapon.toml")).unwrap();
    for (from, to, why) in [
        (", { scanner = 'deep' }", "", "two `steps` or more"),
        (
            "scanner = 'deep'",
            "scanner = 'look'",
            "`look` is no scanner",
        ),
        (
            "scanner = 'deep'",
            "scanner = 'none'",
            "`none` is no scanner",
        ),
        (
            "url = 'local:flow'",
            "url = 'http://127.0.0.1:9'",
            "local:flow",
        ),
        (
            "scanner = 'wide', ports = '22,80' }, { scanner = 'deep'",
            "scanner = 'wide' }, { scanner = 'wide'",
            "",
        ),
    ] {
        desk.write("weapon.toml", &whole);
        desk.change("weapon.toml", from, to);
        let told = desk.ask(&["jobs", "look"]);
        match why {
            "" => drop(told.unwrap()),
            why => assert!(told.as_ref().unwrap_err().contains(why), "{told:?}"),
        }
    }
    // Two programs of the arsenal take turns, so they would wait for each other.
    let text = whole.replace("http://", "local:");
    desk.write("weapon.toml", &text);
    assert!(desk
        .ask(&["jobs", "look"])
        .unwrap_err()
        .contains("one of them runs at a time"));
}

/// The same scan as `action`, for the one job of `wide` that nobody ends.
fn stopped(desk: &Desk, id: &str) {
    desk.ask(&["stop", "look", id]).unwrap();
}

#[test]
fn a_scanner_that_does_not_answer_holds_up_neither_the_stop_nor_the_others() {
    let desk = Desk::new("silent");
    let id = desk.both(&[1]);
    desk.play().silent = vec!["wide"];
    // By now it waits for an answer.
    std::thread::sleep(Duration::from_millis(1500));
    let began = Instant::now();
    stopped(&desk, &id);
    until("the other scanner to be told", || {
        desk.jobs("deep", 1)[0].state == "cancelled"
    });
    assert!(
        began.elapsed() < Duration::from_secs(8),
        "{:?}",
        began.elapsed()
    );
    desk.play().silent.clear();
    assert_eq!(desk.end(&id)["state"], "cancelled");
    assert_eq!(desk.jobs("wide", 2)[1].state, "cancelled");
}

#[test]
fn a_job_that_a_flow_lost_sight_of_holds_the_next_one_back() {
    let desk = Desk::new("sight");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    desk.play().dead = vec!["wide"];
    let end = desk.end(&id);
    assert_eq!(
        (&end["state"], &end["end"]["left"]),
        (&json!("failed"), &json!(1))
    );
    assert_eq!(end["end"]["steps"][0]["state"], "unknown", "{end}");
    // Its guard goes on telling the job to stop, so the job runs only while it ignores that.
    desk.play().deaf = true;
    desk.play().dead.clear();
    desk.play().listless = true;
    let why = desk.scan(action()).unwrap_err();
    assert!(why.contains("no list today") && why.contains(&id), "{why}");
    // The job is told all the same.
    assert!(desk.ask(&["stop", "look", &id]).is_err());
    assert_eq!(desk.play().told.last().unwrap(), "wide-0");
    desk.play().listless = false;
    assert_eq!(desk.jobs("wide", 1)[0].state, "running");
    // A configuration with another log, and one that calls the scanner something else, see it too.
    let whole = std::fs::read_to_string(desk.dir.join("weapon.toml")).unwrap();
    for (from, to) in [
        ("audit.jsonl", "other.jsonl"),
        ("name = 'wide'", "name = 'broad'"),
    ] {
        desk.write(
            "weapon.toml",
            &whole.replace(from, to).replace(
                "scanner = 'wide'",
                if from == "audit.jsonl" {
                    "scanner = 'wide'"
                } else {
                    "scanner = 'broad'"
                },
            ),
        );
        let why = desk.scan(action()).unwrap_err();
        assert!(why.contains("still runs") && why.contains(&id), "{why}");
    }
    desk.write("weapon.toml", &whole);
    // Under another address it is another server for weapon, so nobody can be asked.
    desk.write("weapon.toml", &whole.replace("/wide'", "/wide/'"));
    let why = desk.scan(action()).unwrap_err();
    assert!(why.contains("not in the configuration"), "{why}");
    desk.write("weapon.toml", &whole);
    // A job of somebody else in the same list is neither read nor stopped.
    let other = Job {
        asked: json!({ "label": "theirs", "range": [] }),
        records: vec![],
        state: "running",
    };
    desk.play().jobs.get_mut("wide").unwrap().push(other);
    desk.play().deaf = false;
    stopped(&desk, &id);
    let states: Vec<_> = desk.jobs("wide", 2).iter().map(|job| job.state).collect();
    assert_eq!(states, ["cancelled", "running"]);
    let told = desk.play().told.clone();
    assert!(told.iter().all(|job| job == "wide-0"), "{told:?}");
    let next = desk.scan(action()).unwrap();
    stopped(&desk, &next);
    desk.over(&next);
}

#[test]
fn a_stop_after_a_kill_reaches_every_scanner_that_can_be_asked() {
    let desk = Desk::new("reach");
    let id = desk.both(&[1]);
    desk.kill(&id, true);
    desk.over(&id);
    desk.play().dead = vec!["wide"];
    let why = desk.ask(&["stop", "look", &id]).unwrap_err();
    assert!(why.contains("not every job"), "{why}");
    assert_eq!(desk.jobs("deep", 1)[0].state, "cancelled");
    desk.play().dead.clear();
    stopped(&desk, &id);
    assert_eq!(desk.jobs("wide", 2)[1].state, "cancelled");
}

#[test]
fn a_job_that_ignores_the_stop_is_told_again_and_its_flow_waits() {
    let desk = Desk::new("deaf");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    desk.play().deaf = true;
    stopped(&desk, &id);
    until("the second word", || {
        desk.play()
            .told
            .iter()
            .filter(|job| *job == "wide-0")
            .count()
            > 1
    });
    assert_eq!(
        desk.ask(&["jobs", "look"]).unwrap()["jobs"][0]["state"],
        "running"
    );
    desk.play().deaf = false;
    assert_eq!(desk.end(&id)["state"], "cancelled");
}

#[test]
fn a_job_that_never_stops_is_told_of_and_holds_the_next_flow_back() {
    let desk = Desk::new("never");
    desk.play().deaf = true;
    let mut asked = action();
    (asked["seconds"], asked["ports"]) = (2.into(), "22,80".into());
    let id = desk.scan(asked).unwrap();
    // Two seconds, and half a minute more.
    std::thread::sleep(Duration::from_secs(20));
    let end = desk.end(&id);
    let why = end["end"]["steps"][0]["why"].as_str().unwrap();
    assert!(why.contains("told to stop and goes on"), "{end}");
    assert_eq!(end["end"]["left"], 1);
    let why = desk.scan(action()).unwrap_err();
    assert!(why.contains("still runs"), "{why}");
    let why = desk.ask(&["stop", "look", &id]).unwrap_err();
    assert!(why.contains("still go on"), "{why}");
    // The time of the job is long over, so a scanner that cannot be asked holds nobody back any more.
    desk.play().listless = true;
    let next = desk.scan(action()).unwrap();
    // A question without an answer settles nothing.
    let settled = desk.events(&id).with_file_name("settled");
    assert!(!settled.exists());
    desk.play().deaf = false;
    stopped(&desk, &next);
    desk.over(&next);
    // After a day more it is asked for once more, and then no more.
    let asked = desk.events(&id).with_file_name("asked.json");
    let mut old: Value = serde_json::from_slice(&std::fs::read(&asked).unwrap()).unwrap();
    old["created"] = "2026-01-01T00:00:00Z".into();
    std::fs::write(&asked, old.to_string()).unwrap();
    let next = desk.scan(action()).unwrap();
    assert!(settled.exists());
    desk.play().listless = false;
    stopped(&desk, &next);
    desk.over(&next);
}

#[test]
fn a_stop_counts_until_right_before_the_start() {
    let desk = Desk::new("before");
    let id = desk.scan(long()).unwrap();
    desk.jobs("wide", 1);
    desk.play().silent = vec!["deep"];
    desk.set("wide", 0, vec![record(&ip(1), 22)], "succeeded");
    // By now the flow waits for the plan of the second scanner.
    std::thread::sleep(Duration::from_millis(1500));
    stopped(&desk, &id);
    // By now the flow has heard of it.
    std::thread::sleep(Duration::from_secs(1));
    desk.play().silent.clear();
    let end = desk.end(&id);
    assert_eq!(
        (&end["state"], &end["end"]["left"]),
        (&json!("cancelled"), &json!(0))
    );
    // Neither the host nor the next slice was given to a job.
    assert!(desk.play().jobs["deep"].is_empty());
    assert_eq!(desk.jobs("wide", 1).len(), 1);
}

#[test]
fn a_job_whose_start_got_no_answer_is_ended_by_its_key() {
    let desk = Desk::new("mute");
    (desk.play().mute, desk.play().listless) = (true, true);
    let id = desk.scan(action()).unwrap();
    let end = desk.end(&id);
    assert_eq!(
        (&end["state"], &end["end"]["left"]),
        (&json!("failed"), &json!(1)),
        "{end}"
    );
    assert_eq!(desk.jobs("wide", 1)[0].state, "running");
    (desk.play().mute, desk.play().listless) = (false, false);
    stopped(&desk, &id);
    assert_eq!(desk.jobs("wide", 1)[0].state, "cancelled");
    // One that never came to be could still begin, so the next flow waits for its time.
    (desk.play().mute, desk.play().listless) = (true, true);
    let id = desk.scan(action()).unwrap();
    assert_eq!(desk.end(&id)["end"]["left"], 1);
    (desk.play().mute, desk.play().listless) = (false, false);
    desk.play().jobs.clear();
    let why = desk.scan(action()).unwrap_err();
    assert!(
        why.contains("its job may begin") && why.contains(&id),
        "{why}"
    );
}

#[test]
fn a_program_that_runs_in_the_engagement_holds_a_flow_back() {
    let desk = Desk::new("program");
    let turn = weapon_flow::turn::Turn::first(&desk.dir.join("engagement.toml")).unwrap();
    assert!(desk.scan(action()).unwrap_err().contains("not over yet"));
    drop(turn);
    let id = desk.scan(action()).unwrap();
    stopped(&desk, &id);
    desk.over(&id);
}

/// A server that is told to stop asks no scanner any more and starts no scan, neither in its own process
/// nor in the one that would have kept the flow.
#[test]
fn a_server_that_is_told_to_stop_begins_no_flow() {
    let desk = Desk::new("term");
    let door = "bind = '127.0.0.1:0'\nlocal_token = 'door'\n[modes]";
    desk.change("weapon.toml", "[modes]", door);
    let of_this = format!(
        "--kept.*{}|{}.*--kept",
        desk.dir.display(),
        desk.dir.display()
    );
    let keeps = || {
        let mut pgrep = Command::new("pgrep");
        let found = pgrep.env("LC_ALL", "C").args(["-f", "--", &of_this]);
        found.output().unwrap().status.success()
    };
    // The server's plans and the start's are answered, or none is.
    for answered in [0, 4] {
        desk.play().plans = Some(answered);
        let mut server = serving(desk.command(&["serve"]));
        let url = format!("{}/scan", server.url);
        let asked = std::thread::spawn(move || {
            let input = json!({ "remote": "look", "action": action(), "plan": false });
            let asked = ureq::post(&url).set("authorization", "Bearer door");
            asked.send_json(input).is_ok()
        });
        until("a plan that hangs", || desk.play().hung == 1);
        assert_eq!(keeps(), answered > 0, "who asks for it");
        assert!(server.stop().success());
        assert!(!asked.join().unwrap(), "no scan is told of");
        desk.play().plans = None;
        until("the end of the keeper", || !keeps());
        until("the end of the question", || desk.play().hung == 0);
        let started = desk.play().jobs.values().map(Vec::len).sum::<usize>();
        assert_eq!(started, 0, "no scan was started");
    }
    let log = std::fs::read_to_string(desk.dir.join("audit.jsonl")).unwrap();
    assert!(!log.contains("flow.start"), "{log}");
    let told = desk.ask(&["audit"]).unwrap();
    assert_eq!(
        (&told["state"], &told["open"]["count"]),
        (&json!("whole"), &json!(0))
    );
}

#[test]
fn a_keeper_believes_nothing_of_what_it_is_told() {
    let desk = Desk::new("keeper");
    let keep = |config: &str, name: &str| {
        let kept = json!({ "caller": "x", "label": null, "config": config }).to_string();
        desk.kept(&["--kept", &kept, "scan", name, &action().to_string()])
    };
    let why = keep("another", "look");
    assert!(why.contains("another configuration"), "{why}");
    let mut cfg = weapon_core::Config::load(Some(&desk.dir.join("weapon.toml"))).unwrap();
    cfg.root = std::env::var_os("WEAPON_ROOT").map_or(cfg.root, Into::into);
    let why = keep(&weapon_flow::server::fingerprint(&cfg), "wide");
    assert!(why.contains("`wide` is no flow"), "{why}");
    let config = weapon_flow::server::fingerprint(&cfg);
    let kept = json!({ "caller": "x", "label": null, "config": config }).to_string();
    let why = desk.kept(&["--kept", &kept, "scan", "look", "{}"]);
    assert!(why.contains("targets"), "{why}");
}

#[test]
fn what_a_scanner_does_not_say_plainly_is_no_success() {
    let desk = Desk::new("plain");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    let mut odd = record(&ip(1), 22);
    odd["status"] = "perhaps".into();
    desk.set("wide", 0, vec![odd], "succeeded");
    let end = desk.end(&id);
    assert!(
        end["end"]["why"].as_str().unwrap().contains("`perhaps`"),
        "{end}"
    );
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 2);
    // More than one round reads, and one of them has no address that could be looked at.
    let mut nowhere = record("", 22);
    nowhere["ip"] = Value::Null;
    let mut many: Vec<_> = (0..50).map(|_| record(&ip(1), 22)).collect();
    many.push(nowhere);
    desk.set("wide", 1, many, "succeeded");
    let end = desk.end(&id);
    assert!(
        end["end"]["why"]
            .as_str()
            .unwrap()
            .contains("no IPv4 address"),
        "{end}"
    );
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 3);
    desk.set("wide", 2, vec![record(&ip(1), 22)], "succeeded");
    // The flow before may have started one, and ended it.
    let runs = |job: &Job| job.state == "running";
    until("the second look", || desk.jobs("deep", 1).iter().any(runs));
    let last = desk.jobs("deep", 1).len() - 1;
    let mut odd = record(&ip(1), 22);
    odd["status"] = "perhaps".into();
    desk.set("deep", last, vec![odd], "succeeded");
    assert_eq!(desk.end(&id)["end"]["steps"][1]["failed"], 1);
    // Without a label a job whose start got no answer could not be found.
    desk.change("weapon.toml", "label = \"/label\"", "label = \"\"");
    let why = desk.scan(action()).unwrap_err();
    assert!(why.contains("shows no labels"), "{why}");
}

/// The events of a flow, with names in the place of ids, which are new each time.
fn events(desk: &Desk, id: &str) -> Vec<Value> {
    let out = desk
        .command(&["events", "look", id, "--follow"])
        .output()
        .unwrap();
    let mut text = String::from_utf8(out.stdout).unwrap().replace(id, "FLOW");
    let mut n = 0;
    while let Some(at) = text.find("weapon-") {
        n += 1;
        let key = text[at..at + 39].to_string();
        text = text.replace(&key, &format!("KEY-{n}"));
    }
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// The page is tested with this recording. `WEAPON_RECORD=1` writes it anew.
#[test]
fn the_recording_for_the_page_is_what_a_flow_tells() {
    let desk = Desk::new("recording");
    // Each step waits until the one before is written down, so the order is always the same.
    let wrote = |id: &str, text: &str| desk.wrote(id, text);
    let runs = |id: &str, scan: &str, waiting: usize| {
        let scanner = scan.split('-').next().unwrap();
        // Only the second scanner tells of ports without an answer.
        let silent = if scanner == "deep" { "0" } else { "null" };
        let text = format!(
            r#""scan":"{scan}","scanner":"{scanner}","state":"running","unanswered":{silent},"waiting":{waiting}"#
        );
        wrote(id, &text);
    };
    let ended = |id: &str, scan: &str| {
        let scanner = scan.split('-').next().unwrap();
        let text = format!(r#""scan":"{scan}","scanner":"{scanner}","state":"succeeded""#);
        wrote(id, &text);
    };
    let two = || vec![record(&ip(130), 80), record(&ip(140), 80)];
    let idle = r#""scan":null,"scanner":"deep","state":"waiting","unanswered":0,"waiting":0"#;
    let failed = desk.scan(long()).unwrap();
    runs(&failed, "wide-0", 135);
    wrote(&failed, idle);
    desk.set("wide", 0, vec![record(&ip(1), 22)], "succeeded");
    runs(&failed, "deep-0", 0);
    runs(&failed, "wide-1", 75);
    let ports = vec![record(&ip(1), 22), record(&ip(1), 80)];
    desk.set("deep", 0, ports, "succeeded");
    wrote(&failed, "\"done\":1");
    desk.set("wide", 1, two(), "succeeded");
    runs(&failed, "deep-1", 0);
    runs(&failed, "wide-2", 0);
    desk.set("wide", 2, vec![], "succeeded");
    ended(&failed, "wide-2");
    desk.set("deep", 1, vec![], "failed");
    desk.over(&failed);
    let stopped = desk.scan(long()).unwrap();
    runs(&stopped, "wide-3", 135);
    wrote(&stopped, idle);
    desk.set("wide", 3, vec![record(&ip(1), 22)], "succeeded");
    runs(&stopped, "deep-2", 0);
    runs(&stopped, "wide-4", 75);
    // The first scanner ends before the stop, so that only one job is told. Two hosts wait.
    desk.set("wide", 4, two(), "succeeded");
    runs(&stopped, "wide-5", 0);
    desk.set("wide", 5, vec![], "succeeded");
    ended(&stopped, "wide-5");
    wrote(&stopped, r#""state":"running","unanswered":0,"waiting":2"#);
    // The job ends only after the flow told what stays without a look.
    desk.play().deaf = true;
    let _ = desk.ask(&["stop", "look", &stopped]);
    wrote(&stopped, "\"not_scanned\":2");
    desk.play().deaf = false;
    desk.set("deep", 2, vec![], "cancelled");
    desk.over(&stopped);
    let succeeded = desk.scan(long()).unwrap();
    runs(&succeeded, "wide-6", 135);
    wrote(&succeeded, idle);
    desk.set("wide", 6, vec![record(&ip(1), 22)], "succeeded");
    runs(&succeeded, "deep-3", 0);
    runs(&succeeded, "wide-7", 75);
    // One port is open, and some gave no answer.
    let mut silent = record(&ip(1), 0);
    (silent["port"], silent["ports"], silent["status"]) =
        (Value::Null, "80,99".into(), "filtered".into());
    desk.set("deep", 3, vec![record(&ip(1), 22), silent], "succeeded");
    wrote(&succeeded, "\"done\":1");
    desk.set("wide", 7, vec![], "succeeded");
    runs(&succeeded, "wide-8", 0);
    desk.set("wide", 8, vec![], "succeeded");
    assert_eq!(desk.end(&succeeded)["state"], "succeeded");
    let now = json!({ "failed": events(&desk, &failed), "stopped": events(&desk, &stopped),
        "succeeded": events(&desk, &succeeded) });
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/flow-events.json");
    if std::env::var_os("WEAPON_RECORD").is_some() {
        std::fs::write(file, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
    }
    let then: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(then, now, "WEAPON_RECORD=1 records it anew");
}

impl Desk {
    /// The second scanner is weapon's own server of nmap.
    fn with_nmap(name: &str, engagement: &str) -> Self {
        let desk = Self::new(name);
        desk.write("engagement.toml", engagement);
        let mut cfg: toml::Table =
            toml::from_str(&std::fs::read_to_string(desk.dir.join("weapon.toml")).unwrap())
                .unwrap();
        let nmap = include_str!("../../../federation/nmap.toml");
        let deep = cfg["federation"][1].as_table_mut().unwrap();
        deep.insert("url".into(), "local:nmap".into());
        deep.insert("scan".into(), toml::from_str(nmap).unwrap());
        deep.insert(
            "allow".into(),
            vec!["nmap_scan_start", "nmap_jobs_cancel"].into(),
        );
        cfg["modes"]
            .as_table_mut()
            .unwrap()
            .insert("orchestrate".into(), true.into());
        desk.write("weapon.toml", &toml::to_string(&cfg).unwrap());
        desk
    }

    /// Put a script in the place of nmap, and give the `PATH` that finds it.
    fn program(&self, nmap: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir(self.dir.join("bin")).unwrap();
        self.write("bin/nmap", nmap);
        let all = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(self.dir.join("bin/nmap"), all).unwrap();
        format!("{}/bin:/usr/bin:/bin", self.dir.display())
    }

    /// Each slice of the first scanner finds one host, and the flow goes on to its end.
    fn found_one_by_one(&self, path: &str, hosts: &[(String, u16)], action: &Value) -> Vec<Value> {
        let mut command = self.command(&["scan", "look", &action.to_string()]);
        let out = command.env("PATH", path).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let id = serde_json::from_slice::<Value>(&out.stdout).unwrap()["id"].clone();
        let id = id.as_str().unwrap();
        for (n, (host, port)) in hosts.iter().enumerate() {
            self.jobs("wide", n + 1);
            self.set("wide", n, vec![record(host, *port)], "succeeded");
            // nmap looks at this host while the next slice runs, if there is one.
            let done = format!("\"done\":{}", n + 1);
            self.wrote(id, &done);
        }
        if self.jobs("wide", hosts.len()).len() > hosts.len() {
            self.set("wide", hosts.len(), vec![], "succeeded");
        }
        let end = self.end(id);
        assert_eq!(end["state"], "succeeded", "{end}");
        self.records(id)
    }

    fn records(&self, id: &str) -> Vec<Value> {
        let told = self.ask(&["records", "look", id]).unwrap();
        told["records"].as_array().unwrap().clone()
    }
}

#[test]
fn nmap_looks_at_each_host_while_the_first_scan_runs() {
    let engagement = ALL;
    let desk = Desk::with_nmap("nmap", engagement);
    // Each run of nmap answers for the address that it was given.
    let nmap = r#"#!/bin/sh
for last; do :; done
echo "<host><address addr=\"${last%%[-/]*}\"/><ports><extraports state=\"filtered\" count=\"3\"/>"
echo '<port protocol="tcp" portid="80"><state state="open"/><service name="http"/></port></ports></host>'
echo '<runstats><finished exit="success"/></runstats>'
"#;
    let path = desk.program(nmap);
    let hosts = [(ip(1), 80), (ip(130), 80)];
    let records = desk.found_one_by_one(&path, &hosts, &long());
    assert_eq!(desk.jobs("wide", 3).len(), 3);
    let found: Vec<_> = records.iter().map(|r| (&r["ip"], &r["service"])).collect();
    let http = json!("http");
    assert_eq!(found, [(&json!(ip(1)), &http), (&json!(ip(130)), &http)]);
}

const ALL: &str = "reference = 'letter'\ntargets = ['192.0.2.0/24']\nports = '1-1000'\n\
    rate = 1000\nseconds = 600\nexpires = '2999-01-01T00:00:00Z'";

#[test]
fn a_step_with_nmap_waits_for_another_run_of_it() {
    let desk = Desk::with_nmap("beside", ALL);
    let go = desk.dir.join("go");
    let nmap = r#"#!/bin/sh
for last; do :; done
n=2
case $last in 192.0.2.12*) n=1; while [ ! -e GO ]; do sleep 0.1; done;; esac
echo '<runstats><finished exit="success"/>'
echo "<hosts up=\"0\" down=\"$n\" total=\"$n\"/></runstats>"
"#;
    let nmap = nmap.replace("GO", &go.display().to_string());
    let path = desk.program(&nmap);
    let start = |scanner: &str, action: &Value| {
        let mut command = desk.command(&["scan", scanner, &action.to_string()]);
        let out = command.env("PATH", &path).output().unwrap();
        let why = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{why}");
        let told: Value = serde_json::from_slice(&out.stdout).unwrap();
        told["id"].as_str().unwrap().to_string()
    };
    let mut asked = action();
    asked["exclude"] = json!([ip(2)]);
    let id = start("look", &asked);
    desk.jobs("wide", 1);
    let mut one = action();
    one["targets"] = json!([ip(12)]);
    start("deep", &one);
    // nmap refuses a list with an excluded address, also between two others.
    let found = [1, 3].map(|n| record(&ip(n), 22)).to_vec();
    desk.set("wide", 0, found, "succeeded");
    // The first scan is over, and the hosts wait for as long as the other run goes on.
    desk.wrote(&id, r#""unanswered":0,"waiting":2"#);
    std::thread::sleep(Duration::from_secs(1));
    let events = std::fs::read_to_string(desk.events(&id)).unwrap();
    assert_eq!(events.matches("\"began\"").count(), 1, "{events}");
    std::fs::write(go, "").unwrap();
    let end = desk.end(&id);
    assert_eq!(end["state"], "succeeded", "{end}");
    assert_eq!(end["end"]["steps"][1]["done"], 2);
}

#[test]
fn nmap_does_not_outlive_the_flow_that_started_it() {
    for both in [false, true] {
        let desk = Desk::with_nmap(&format!("outlive{both}"), ALL);
        let told = desk.dir.join("pid");
        let nmap = format!("#!/bin/sh\necho $$ > {}\nexec sleep 60\n", told.display());
        let path = desk.program(&nmap);
        // Not every machine has an nmap of its own.
        let start = || {
            let mut command = desk.command(&["scan", "look", &long().to_string()]);
            command.env("PATH", &path).output().unwrap()
        };
        let out = start();
        let id = serde_json::from_slice::<Value>(&out.stdout).unwrap()["id"].clone();
        let id = id.as_str().unwrap();
        desk.jobs("wide", 1);
        desk.set("wide", 0, vec![record(&ip(1), 22)], "succeeded");
        desk.jobs("wide", 2);
        let pid = || std::fs::read_to_string(&told).unwrap_or_default();
        until("nmap", || pid().ends_with('\n'));
        let lives = || {
            let asked = Command::new("/bin/kill")
                .args(["-0", pid().trim()])
                .output();
            asked.unwrap().status.success()
        };
        assert!(lives());
        desk.kill(id, both);
        if both {
            // Nobody is left to end them. The next flow is told whose they are and what to do.
            desk.over(id);
            let why = String::from_utf8(start().stderr).unwrap();
            assert!(
                why.contains(id) && why.contains("weapon stop look"),
                "{why}"
            );
            assert!(lives());
            desk.ask(&["stop", "look", id]).unwrap();
        }
        until("the end of nmap", || !lives());
        until("the end of the first scan", || {
            desk.jobs("wide", 2)[1].state == "cancelled"
        });
    }
}

/// What an end names a line of the log by.
fn hash_of(line: &Value) -> String {
    weapon_core::library::hash(format!("{line}\n").as_bytes())
}

#[test]
fn a_flow_whose_process_is_killed_ends_its_scans_itself() {
    let desk = Desk::new("alone");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    desk.wrote(&id, "\"began\"");
    // The scanner cannot be asked at first, so more than one try is needed.
    desk.play().dead = vec!["wide"];
    desk.kill(&id, false);
    std::thread::sleep(Duration::from_secs(8));
    assert_eq!(desk.over(&id)["state"], "lost");
    desk.play().dead.clear();
    let ended = || desk.ask(&["jobs", "look"]).unwrap()["jobs"][0].clone();
    until("the end", || ended()["state"] == "failed");
    let end = desk.end(&id)["end"].clone();
    assert!(end["why"].as_str().unwrap().contains("was killed"), "{end}");
    assert_eq!(
        (&end["left"], &end["unanswered"]),
        (&json!(0), &Value::Null)
    );
    assert_eq!(desk.jobs("wide", 1)[0].state, "cancelled");
    let log = std::fs::read_to_string(desk.dir.join("audit.jsonl")).unwrap();
    assert!(log.contains("flow.left"));
    let line = |action: &str| -> Value {
        let mut all = log.lines().map(|l| l.parse::<Value>().unwrap());
        all.find(|l| l["action"] == action).unwrap()
    };
    assert_eq!(
        line("flow.end")["of"],
        hash_of(&line("flow.start")),
        "{log}"
    );
    // Somebody stops the next one while it is cleaned up after: that is how it ended.
    let next = desk.scan(action()).unwrap();
    desk.jobs("wide", 2);
    desk.wrote(&next, "\"began\"");
    desk.kill(&next, false);
    stopped(&desk, &next);
    until("the second end", || {
        let log = std::fs::read_to_string(desk.dir.join("audit.jsonl")).unwrap();
        let ends = log
            .lines()
            .filter(|l| l.contains("flow.left") || l.contains("\"flow.end\""));
        ends.filter(|l| l.contains(&next)).count() == 2
    });
    // The stop and the guard are at it at once, and one of them tells the end.
    std::thread::sleep(Duration::from_secs(2));
    let log = std::fs::read_to_string(desk.dir.join("audit.jsonl")).unwrap();
    let ends = log.lines().filter(|l| l.contains("\"flow.end\""));
    assert_eq!(ends.filter(|l| l.contains(&next)).count(), 1, "{log}");
    assert_eq!(desk.over(&next)["state"], "cancelled");
    assert_eq!(desk.jobs("wide", 2)[1].state, "cancelled");
}

#[test]
fn ports_without_an_answer_are_counted_in_every_step() {
    let desk = Desk::new("silence");
    let steps = "{ scanner = 'wide', ports = '22,80' }, { scanner = 'deep' }";
    let turned = "{ scanner = 'deep', ports = '22,80' }, { scanner = 'wide' }";
    desk.change("weapon.toml", steps, turned);
    let silent = |ports: &str| {
        let mut silent = record(&ip(2), 0);
        silent["port"] = Value::Null;
        (silent["ports"], silent["status"]) = (ports.into(), "filtered".into());
        silent
    };
    let id = desk.scan(action()).unwrap();
    desk.jobs("deep", 1);
    desk.set("deep", 0, vec![silent("22,80")], "succeeded");
    let end = desk.end(&id);
    assert_eq!(end["state"], "succeeded", "{end}");
    let steps = &end["end"]["steps"];
    assert_eq!(
        (&steps[0]["unanswered"], &steps[1]["unanswered"]),
        (&json!(2), &Value::Null)
    );
    let sum = |id: &str| {
        let job = json!({ "job": id }).to_string();
        let told = desk.ask(&["call", "look", "flow_jobs_get", &job]).unwrap();
        told.to_string()
    };
    // The second scanner does not tell of such ports, so nobody knows how many there are.
    assert_eq!(end["end"]["unanswered"], Value::Null);
    assert!(sum(&id).contains(r#""unanswered":null"#), "{}", sum(&id));
    // They are records of the flow though they are of its first step, or they would look closed.
    let told = desk.records(&id);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["ip"], &told[0]["ports"], &told[0]["status"]),
        (&json!(ip(2)), &json!("22,80"), &json!("filtered"))
    );
    // When both tell of them, the sum is known.
    let both = "closed = [\"closed\"]\nunanswered = [\"filtered\"]\nports = \"/ports\"\nsteady";
    desk.change("weapon.toml", "closed = [\"closed\"]\nsteady", both);
    let id = desk.scan(action()).unwrap();
    desk.jobs("deep", 2);
    let seen = vec![record(&ip(1), 22), silent("22,80")];
    desk.set("deep", 1, seen, "succeeded");
    desk.jobs("wide", 1);
    let mut rest = silent("1-10");
    rest["ip"] = ip(1).into();
    desk.set("wide", 0, vec![rest], "succeeded");
    let end = desk.end(&id);
    assert_eq!(end["end"]["unanswered"], 12, "{end}");
    assert!(sum(&id).contains(r#""unanswered":12"#), "{}", sum(&id));
    assert_eq!(desk.records(&id).len(), 2);
    let id = desk.scan(action()).unwrap();
    desk.jobs("deep", 3);
    let mut nothing = silent("");
    nothing["ports"] = Value::Null;
    desk.set("deep", 2, vec![nothing], "succeeded");
    let end = desk.end(&id);
    let why = end["end"]["why"].as_str().unwrap();
    assert!(why.contains("cannot be read"), "{end}");
}

#[test]
fn a_flow_whose_scanner_goes_beyond_what_it_was_asked_for_has_failed() {
    let desk = Desk::new("beyond");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    let mut up = record(&ip(3), 0);
    (up["proto"], up["status"]) = ("icmp".into(), "up".into());
    let mut closed = record(&ip(4), 999);
    closed["status"] = "closed".into();
    let mut udp = record(&ip(5), 22);
    udp["proto"] = "udp".into();
    // One port in the list and another beside it, and no port of this world.
    let mut two = record(&ip(6), 999);
    two["ports"] = "80".into();
    let far = json!({ "ip": ip(8), "port": 70000, "proto": "tcp", "status": "open" });
    // A port and a protocol that nobody asked for, of hosts that are permitted.
    let records = vec![up, record(&ip(1), 22), closed, udp, two, far];
    desk.set("wide", 0, records, "succeeded");
    assert_eq!(desk.jobs("deep", 1)[0].asked["range"], json!([ip(1)]));
    // The second step looks at one host and tells of another, and once its list of ports says nothing.
    let mut nothing = record(&ip(1), 80);
    nothing["ports"] = "".into();
    let told = vec![record(&ip(1), 22), record(&ip(7), 22), nothing];
    desk.set("deep", 0, told, "succeeded");
    let end = desk.end(&id);
    assert_eq!(end["state"], "failed", "{end}");
    let steps = &end["end"]["steps"];
    let outside = (&steps[0]["outside"], &steps[1]["outside"]);
    assert_eq!(outside, (&json!(4), &json!(2)), "{end}");
    assert_eq!(
        (&steps[0]["found"], &steps[1]["found"]),
        (&json!(1), &json!(1))
    );
    assert!(
        steps[0]["why"].as_str().unwrap().contains("the port 999"),
        "{end}"
    );
    assert!(steps[1]["why"].as_str().unwrap().contains(&ip(7)), "{end}");
    let job = json!({ "job": id }).to_string();
    let told = desk.ask(&["call", "look", "flow_jobs_get", &job]).unwrap();
    assert!(told.to_string().contains("not asked for"), "{told}");
    // Such a host is none of what the flow found.
    let told = desk.ask(&["records", "look", &id]).unwrap();
    let found: Vec<_> = told["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["ip"])
        .collect();
    assert_eq!(found, [&json!(ip(1))]);
    let log = std::fs::read_to_string(desk.dir.join("audit.jsonl")).unwrap();
    assert_eq!(log.matches("flow.outside").count(), 2);
}

#[test]
fn a_flow_whose_scanner_leaves_the_permitted_addresses_is_stopped() {
    // Another network, an excluded host, and an address that no engagement can name.
    let far = "an address that is not IPv4";
    for (n, (host, told)) in [
        ("198.51.100.7", "198.51.100.7"),
        ("192.0.2.9", "192.0.2.9"),
        ("2001:db8::7", far),
    ]
    .into_iter()
    .enumerate()
    {
        let desk = Desk::new(&format!("leaves{n}"));
        let id = desk.scan(action()).unwrap();
        desk.jobs("wide", 1);
        let mut closed = record(host, 22);
        closed["status"] = "closed".into();
        desk.set("wide", 0, vec![closed], "running");
        let end = desk.end(&id);
        let why = end["end"]["why"].as_str().unwrap();
        assert!(
            why.contains(told) && why.contains("nobody permitted"),
            "{end}"
        );
        assert_eq!(end["state"], "failed");
        assert_eq!(desk.jobs("wide", 1)[0].state, "cancelled");
        assert!(desk.play().jobs.get("deep").is_none_or(Vec::is_empty));
    }
}

#[test]
fn a_start_without_an_answer_holds_the_next_flow_back_until_its_job_is_ended() {
    let desk = Desk::new("onway");
    desk.change("weapon.toml", "timeout_seconds = 20", "timeout_seconds = 2");
    desk.play().delay = Duration::from_secs(20);
    let id = desk.scan(action()).unwrap();
    let end = desk.end(&id);
    assert_eq!(end["end"]["left"], 1, "{end}");
    assert!(desk.play().jobs.get("wide").is_none_or(Vec::is_empty));
    desk.play().delay = Duration::ZERO;
    let why = desk.scan(action()).unwrap_err();
    assert!(
        why.contains("its job may begin") && why.contains(&id),
        "{why}"
    );
    let why = desk.ask(&["stop", "look", &id]).unwrap_err();
    assert!(why.contains("its job may begin"), "{why}");
    // It arrives, and the guard of the flow is still there to end it.
    until("the end of the late job", || {
        desk.jobs("wide", 1)[0].state == "cancelled"
    });
    let settled = desk.events(&id).with_file_name("settled");
    until("the word of the guard", || settled.exists());
    let left = || {
        let end = std::fs::read(settled.with_file_name("end")).unwrap();
        serde_json::from_slice::<Value>(&end).unwrap()["left"].clone()
    };
    until("the end anew", || left() == 0);
    let next = desk.scan(action()).unwrap();
    stopped(&desk, &next);
    desk.over(&next);
}

#[test]
fn a_flow_without_its_guard_starts_nothing_more() {
    let desk = Desk::new("noguard");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    desk.wrote(&id, "\"began\"");
    desk.unguard();
    let end = desk.end(&id);
    let why = end["end"]["why"].as_str().unwrap();
    assert!(why.contains("its guard is gone"), "{end}");
    assert_eq!(desk.jobs("wide", 1)[0].state, "cancelled");
}

#[test]
fn the_guard_reaches_every_scanner_at_once_and_needs_no_folder() {
    let desk = Desk::new("atonce");
    // An entry for the same server that may not cancel, and stands before the other.
    let text = std::fs::read_to_string(desk.dir.join("weapon.toml")).unwrap();
    let at = text.find("[[federation]]\nname = 'wide'").unwrap();
    let more = text[at..].find("[[federation]]\nname = 'deep'").unwrap();
    let twin = text[at..at + more].replace("name = 'wide'", "name = 'twin'");
    let twin = twin.replace("'wide_scan_start', 'wide_jobs_cancel'", "'wide_scan_start'");
    desk.write(
        "weapon.toml",
        &format!("{}{twin}{}", &text[..at], &text[at..]),
    );
    let id = desk.both(&[1]);
    desk.play().silent = vec!["wide"];
    desk.kill(&id, false);
    let killed = Instant::now();
    std::fs::remove_dir_all(desk.events(&id).parent().unwrap()).unwrap();
    until("the other scanner to be told", || {
        desk.jobs("deep", 1)[0].state == "cancelled"
    });
    assert!(
        killed.elapsed() < Duration::from_secs(10),
        "{:?}",
        killed.elapsed()
    );
    desk.play().silent.clear();
    until("the first one", || {
        desk.jobs("wide", 2)[1].state == "cancelled"
    });
}

#[test]
fn a_list_that_lags_behind_the_start_ends_no_flow() {
    let desk = Desk::new("lags");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    desk.wrote(&id, "\"began\"");
    std::thread::sleep(Duration::from_millis(500));
    desk.play().lags = 2;
    desk.set("wide", 0, vec![record(&ip(1), 22)], "succeeded");
    desk.jobs("deep", 1);
    desk.set("deep", 0, vec![record(&ip(1), 22)], "succeeded");
    let end = desk.end(&id);
    assert_eq!(end["state"], "succeeded", "{end}");
    assert_eq!(desk.play().lags, 0);
}

#[test]
fn a_job_that_is_not_listed_with_its_label_is_ended() {
    let desk = Desk::new("hides");
    desk.play().hides = true;
    let id = desk.scan(action()).unwrap();
    let end = desk.end(&id);
    let why = end["end"]["why"].as_str().unwrap();
    assert!(why.contains("does not list the job wide-0"), "{end}");
    assert_eq!(desk.jobs("wide", 1)[0].state, "cancelled");
}

#[test]
fn a_scanner_that_takes_no_label_is_no_step() {
    let desk = Desk::new("nameless");
    let id = desk.scan(action()).unwrap();
    desk.jobs("wide", 1);
    desk.wrote(&id, "\"began\"");
    desk.kill(&id, true);
    desk.over(&id);
    // The scanner was started anew and gave the same id to somebody else's job.
    let own = desk.play().jobs["wide"][0].asked["label"].clone();
    let label = |label: &Value| {
        desk.play().jobs.get_mut("wide").unwrap()[0].asked["label"] = label.clone();
    };
    label(&"theirs".into());
    stopped(&desk, &id);
    assert_eq!(desk.jobs("wide", 1)[0].state, "running");
    label(&own);
    // It shows no labels any more. The name alone does not say whose the job is.
    std::fs::remove_file(desk.dir.join("audit.jsonl.jobs").join(&id).join("settled")).unwrap();
    desk.play().nameless = true;
    let why = desk.ask(&["stop", "look", &id]).unwrap_err();
    assert!(why.contains("whose the job is"), "{why}");
    assert_eq!(desk.jobs("wide", 1)[0].state, "running");
    let plan = desk.ask(&["scan", "look", &action().to_string(), "--plan"]);
    let why = plan.unwrap_err();
    assert!(
        why.contains("the step wide") && why.contains("takes no label"),
        "{why}"
    );
    assert!(desk.scan(action()).unwrap_err().contains("takes no label"));
    assert_eq!(desk.play().jobs["wide"].len(), 1);
}

/// Sends to this machine only.
#[test]
#[ignore = "runs the real nmap"]
fn the_real_nmap_is_the_second_step_of_a_flow() {
    let open = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = open.local_addr().unwrap().port();
    let engagement = format!(
        "reference = 'this machine'\ntargets = ['127.0.0.1']\nports = '{port}'\nrate = 100\n\
        seconds = 60\nexpires = '2999-01-01T00:00:00Z'"
    );
    let desk = Desk::with_nmap("real", &engagement);
    desk.change("weapon.toml", "22,80", &port.to_string());
    let action = json!({ "targets": ["127.0.0.1"], "ports": port.to_string(), "rate": 100,
        "seconds": 60 });
    let path = std::env::var("PATH").unwrap();
    let records = desk.found_one_by_one(&path, &[("127.0.0.1".into(), port)], &action);
    assert_eq!((records.len(), &records[0]["port"]), (1, &port.into()));
}

/// The port that is open in the network of `scripts/lab.sh`.
const OPEN: u16 = 8022;

/// The hosts of that network. The test below starts this one inside it.
#[test]
#[ignore = "is started by the_real_masscan_and_the_real_nmap_are_one_flow"]
fn the_hosts_of_the_lab() {
    if std::env::var_os("WEAPON_LAB_HOSTS").is_none() {
        return;
    }
    let hosts = [7, 8, 9].map(|n| TcpListener::bind((ip(n), OPEN)).unwrap());
    let hosts = hosts.map(|host| {
        std::thread::spawn(move || {
            for _ in host.incoming() {
                println!("connected to {}", host.local_addr().unwrap().ip());
            }
        })
    });
    println!("ready");
    hosts.into_iter().for_each(|host| host.join().unwrap());
}

/// Both programs send, in a network that has no way out.
#[test]
#[ignore = "runs the real masscan and nmap inside scripts/lab.sh"]
fn the_real_masscan_and_the_real_nmap_are_one_flow() {
    let lab = std::env::var("WEAPON_LAB").expect("run it inside scripts/lab.sh");
    let mut hosts = Command::new("ip");
    hosts.args(["netns", "exec", &lab]);
    hosts.arg(std::env::current_exe().unwrap());
    hosts.args([
        "--ignored",
        "--exact",
        "the_hosts_of_the_lab",
        "--nocapture",
    ]);
    let hosts = hosts.env("WEAPON_LAB_HOSTS", "1").stdout(Stdio::piped());
    let mut hosts = common::Ended(hosts.spawn().unwrap());
    let mut said = BufReader::new(hosts.0.stdout.take().unwrap()).lines();
    assert!(said.any(|line| line.unwrap().contains("ready")));

    let masscan = common::start("WEAPON_MASSCAND", "masscan", |command, port, dir| {
        command.args(["--mcp", "--allow", "192.0.2.0/24"]);
        command.arg(format!("--listen=127.0.0.1:{port}"));
        command.arg("--state-dir").arg(dir);
    });
    let engagement = format!(
        "reference = 'a network without a way out'\ntargets = ['192.0.2.0/24']\n\
        exclude = ['{}']\nports = '{OPEN}-{}'\nrate = 2\nseconds = 400\n\
        expires = '2999-01-01T00:00:00Z'",
        ip(9),
        OPEN + 1
    );
    let desk = Desk::with_nmap("lab", &engagement);
    desk.change("weapon.toml", "22,80", &OPEN.to_string());
    desk.change("weapon.toml", "wide_", "masscan_");
    let text = std::fs::read_to_string(desk.dir.join("weapon.toml")).unwrap();
    let old = text.lines().find(|line| line.ends_with("/wide\"")).unwrap();
    desk.change("weapon.toml", old, &format!("url = \"{}\"", masscan.url));

    let ports = format!("{OPEN}-{}", OPEN + 1);
    // So slow that masscan needs more than two minutes, and nmap looks at a host between its slices.
    let action = json!({ "targets": ["192.0.2.0/24"], "ports": ports, "rate": 2, "seconds": 400 });
    let id = desk.scan(action).unwrap();
    within(450, "the end of the flow", || {
        desk.ask(&["jobs", "look"]).unwrap()["jobs"][0]["state"] != "running"
    });
    let end = desk.end(&id);
    let events = std::fs::read_to_string(desk.events(&id)).unwrap();
    assert_eq!(end["state"], "succeeded", "{end}\n{events}");
    let steps = &end["end"]["steps"];
    let counts = [
        &steps[0]["found"],
        &steps[1]["done"],
        &steps[0]["outside"],
        &steps[1]["outside"],
    ];
    assert_eq!(counts, [2, 2, 0, 0], "{steps}");
    // nmap began while masscan still ran.
    let places = |name: &str, place: u64| -> Vec<usize> {
        let of_this = |line: &str| {
            let event: Value = serde_json::from_str(line).unwrap();
            event["event"] == name && event["place"] == place
        };
        let all = events.lines().enumerate();
        all.filter(|(_, line)| of_this(line))
            .map(|(n, _)| n)
            .collect()
    };
    let (looks, slices) = (places("began", 2), places("ended", 1));
    assert!(
        slices.len() > 1 && looks[0] < slices[slices.len() - 1],
        "{events}"
    );
    let told = desk.ask(&["records", "look", &id]).unwrap();
    let records = told["records"].as_array().unwrap().iter();
    let open = records.filter(|record| record["status"] == "open");
    let open: std::collections::BTreeSet<_> = open
        .map(|record| (record["ip"].to_string(), record["port"].as_u64().unwrap()))
        .collect();
    let wanted = [7, 8].map(|n| (json!(ip(n)).to_string(), u64::from(OPEN)));
    assert_eq!(open, wanted.into());
    // The excluded host is open as well. Neither a connection nor a single packet came to it.
    drop(hosts);
    let heard: Vec<String> = said.map_while(Result::ok).collect();
    assert!(
        !heard.is_empty() && !heard.iter().any(|line| line.contains(&ip(9))),
        "{heard:?}"
    );
    let mut counted = Command::new("ip");
    counted.args(["netns", "exec", &lab, "iptables", "-nvxL", "INPUT"]);
    let counted = String::from_utf8(counted.output().unwrap().stdout).unwrap();
    let packets = |host: String| {
        let line = counted.lines().find(|line| line.contains(&host)).unwrap();
        line.split_whitespace()
            .next()
            .unwrap()
            .parse::<u64>()
            .unwrap()
    };
    assert!(packets(ip(7)) > 0 && packets(ip(8)) > 0, "{counted}");
    assert_eq!(packets(ip(9)), 0, "{counted}");
}

#[test]
fn a_plan_over_http_names_the_steps() {
    let desk = Desk::new("http");
    let text = std::fs::read_to_string(desk.dir.join("weapon.toml")).unwrap();
    desk.write(
        "weapon.toml",
        &format!("bind = '{ANY}'\nlocal_token = 'local'\n{text}"),
    );
    let server = serving(desk.command(&["serve"]));
    let scan = |plan: bool| {
        let asked =
            ureq::post(&format!("{}/scan", server.url)).set("authorization", "Bearer local");
        let input = json!({ "remote": "look", "action": action(), "plan": plan });
        asked
            .send_json(input)
            .unwrap()
            .into_json::<Value>()
            .unwrap()
    };
    let plan = scan(true);
    // The most and the least that a job of it gets. The flow is judged with its rate and no sum above.
    let steps = json!([{ "scanner": "wide", "ports": "22,80", "rate": 100.0, "share": 50.0 },
        { "scanner": "deep", "ports": "1-1000", "rate": 100.0, "share": 50.0 }]);
    assert_eq!(
        (&plan["steps"], &plan["rate"]),
        (&steps, &json!(100.0)),
        "{plan}"
    );
    assert!(desk.play().jobs.get("wide").is_none_or(Vec::is_empty));
    // The job is held to the same plan.
    let job = scan(false);
    assert_eq!(job["plan"]["steps"], steps, "{job}");
    let id = job["id"].as_str().unwrap();
    desk.jobs("wide", 1);
    desk.ask(&["stop", "look", id]).unwrap();
    assert_eq!(desk.end(id)["state"], "cancelled");
}
