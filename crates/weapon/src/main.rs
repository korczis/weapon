//! weapon: a penetration testing tool that drives standard and custom tools as one.

mod app;
mod case;
mod door;
mod follow;
mod http;
mod live;
mod mcp;
mod openapi;
mod outbox;
mod pages;
mod routes;
mod token;

use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use clap::{Parser, Subcommand};
use serde_json::json;
use weapon_arsenal::{catalog, Asked, Mode};
use weapon_core::audit::{Audit, Start};
use weapon_core::capability::CapabilityKind;
use weapon_core::catalogue::to_approve;
use weapon_core::config::RemoteMcp;
use weapon_core::engagement::Engagement;
use weapon_core::jobs;
use weapon_core::lookup::Lookups;
use weapon_core::operations::Desk;
use weapon_core::reactor::{Event, Limits, Reactor, Told};
use weapon_core::registry::{unknown, Call};
use weapon_core::remote::Hub;
use weapon_core::request::Invoke;
use weapon_core::rhai_engine;
use weapon_core::transport::Transport;
use weapon_core::{Config, Registry};
use weapon_flow::document;
use weapon_flow::lookup;
use weapon_flow::server::{self, fingerprint, planned, Again, Keeping, Server, What};
use weapon_flow::store::Request;
use weapon_flow::turn::Turn;
use weapon_flow::Go;

#[derive(Parser, Debug)]
#[command(
    name = "weapon",
    version,
    about = "Penetration testing tool: your scanner, radio and scripts, run as one"
)]
struct Cli {
    /// Path to a TOML config file.
    #[arg(long, global = true, env = "WEAPON_CONFIG")]
    config: Option<PathBuf>,

    /// The folder whose scripts and recipes become tools.
    #[arg(long, global = true, env = "WEAPON_ROOT")]
    root: Option<PathBuf>,

    /// Set by weapon when it starts itself to guard a program of the arsenal.
    #[arg(long, hide = true)]
    guarded: bool,
    /// Set by weapon itself: this process keeps a job of the arsenal for the caller told here, and
    /// answers its id.
    #[arg(long, global = true, hide = true, value_name = "JSON", value_parser = keeping)]
    kept: Option<Keeping>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Print discovered capabilities as JSON and exit.
    Discover,
    /// Print the OpenAPI document as JSON and exit.
    Openapi,
    /// List capabilities as a table.
    List {
        /// Filter by substring over id/name/description.
        #[arg(long)]
        query: Option<String>,
        /// Only one kind, such as just_recipe or script.
        #[arg(long, value_parser = CapabilityKind::parse)]
        kind: Option<CapabilityKind>,
        /// Only what carries this tag.
        #[arg(long)]
        tag: Option<String>,
    },
    /// Describe one capability as JSON.
    Describe {
        /// The capability's id, as `weapon list` shows it.
        id: String,
    },
    /// The active modes and, in introspect mode, how many capabilities of each kind there are.
    Summary,
    /// The functions weapon gives to a Rhai script, as JSON.
    Functions,
    /// Invoke a capability by id.
    Invoke {
        /// Run it only if its definition still has this sha256, as `weapon manifest` told it.
        #[arg(long, value_name = "SHA256")]
        expect: Option<String>,
        /// The capability's id, as `weapon list` shows it.
        id: String,
        /// Extra arguments passed through to the capability.
        args: Vec<String>,
    },
    /// Every capability with its danger and the hash of what defines it, as JSON. Runs nothing.
    Manifest,
    /// The programs, libraries and joined servers behind weapon and the state of each, as JSON. Asks nobody.
    Providers,
    /// What was added, removed or changed since a manifest.
    Drift {
        /// A file with the output of `weapon manifest`.
        before: PathBuf,
        /// A later one. Without it the tree is read now.
        after: Option<PathBuf>,
    },
    /// Run a Rhai pipeline script from a file.
    Rhai {
        /// The file that holds the script.
        file: PathBuf,
        /// Only say whether the script parses; exit 1 with the place when it does not.
        #[arg(long)]
        check: bool,
    },
    /// List the tools of a federated MCP server.
    Tools {
        /// The server's name in the configuration.
        remote: String,
        /// Print the lines that approve the tools which wait or have changed, for you to read and to
        /// paste into the configuration. Nothing is written.
        #[arg(long)]
        approve: bool,
    },
    /// Search the tools of the joined servers that may be called.
    FindTools {
        /// Words that the id or the description of a tool holds, all of them.
        words: Vec<String>,
        /// Only this server.
        #[arg(long)]
        remote: Option<String>,
        /// Also the tools that may not be called, such as those that wait for your decision.
        #[arg(long)]
        all: bool,
        /// `next` of the page before.
        #[arg(long, default_value_t = 0)]
        after: usize,
    },
    /// Read the whole contract of a few tools.
    ReadTools {
        /// Their ids, as `weapon find-tools` shows them: server/tool.
        #[arg(required = true)]
        tools: Vec<String>,
    },
    /// Call a tool of a federated MCP server.
    Call {
        /// The server's name in the configuration.
        remote: String,
        /// The tool's name, as `weapon tools` shows it.
        tool: String,
        /// The tool's arguments, as a JSON object.
        #[arg(default_value = "{}", value_parser = object)]
        json: serde_json::Value,
    },
    /// Run one scan through a federated scanner, inside the engagement of the configuration.
    Scan {
        /// The scanner's name in the configuration.
        remote: String,
        /// {"targets":[..],"ports":"80,443","rate":100,"seconds":60,"exclude":[..],"offline":true}
        #[arg(value_parser = object)]
        action: serde_json::Value,
        /// Only ask the scanner what it would do, and judge the answer.
        #[arg(long)]
        plan: bool,
    },
    /// Ask a library of the configuration, in JSON. Each question given is asked in turn.
    Library {
        /// The library's name in the configuration.
        name: String,
        /// The questions, each a JSON object.
        #[arg(value_parser = object)]
        questions: Vec<serde_json::Value>,
    },
    /// The jobs a scanner lists, in its order, and which of them are not over.
    Jobs {
        /// The scanner's name in the configuration.
        remote: String,
    },
    /// One page of what a job found, also of an old job whose events the scanner forgot (its texts
    /// are untrusted).
    Records {
        /// The scanner's name in the configuration.
        remote: String,
        /// The job's id, from the answer of `scan` or `jobs`.
        job: String,
        /// How many records to skip: `next` of the page before.
        #[arg(long, default_value_t = 0)]
        offset: u64,
    },
    /// The engagement in force: what it grants and until when, or why there is none.
    Engagement,
    /// Check the audit log: whether its chain is whole, what began and has no end, and whether it still
    /// holds a line that you noted.
    ///
    /// Exit 0 when the chain is whole, 1 when it is broken, the noted line is not held or the log cannot
    /// be read, and 3 when no line has a number or some lines cannot be read.
    #[command(after_long_help = weapon_core::chain::LIMIT)]
    Audit {
        /// The hash of the noted line, such as `last.hash` of an earlier answer.
        #[arg(long)]
        hash: Option<String>,
        /// Instead of the hash, the noted line itself, exactly as it stood in the log.
        #[arg(long, conflicts_with = "hash")]
        line: Option<String>,
        /// Have each `[[witness]]` with a `command` sign how far the log stands. Exit 1 when one of them
        /// did not.
        #[arg(long, conflicts_with_all = ["hash", "line"])]
        witness: bool,
        /// Take a text that somebody signed about the log, with its signature beside it in FILE.sig.
        #[arg(long, value_name = "FILE", conflicts_with_all = ["hash", "line", "witness"])]
        signed: Option<PathBuf>,
    },
    /// Ask a scanner to cancel a job, and tell the state it then says; the job is over only when
    /// it says so.
    Stop {
        /// The scanner's name in the configuration.
        remote: String,
        /// The job's id, from the answer of `scan` or `jobs`.
        job: String,
    },
    /// One page of what a scan found, after a cursor; with --follow every event until the job is
    /// over, one line of JSON each.
    Events {
        /// The scanner's name in the configuration.
        remote: String,
        /// The job's id, from the answer of `scan` or `jobs`.
        job: String,
        /// Tell only what comes after this cursor, the `cursor` of the page before.
        #[arg(long, default_value_t = 0)]
        after: u64,
        /// Go on until the job is over.
        #[arg(long)]
        follow: bool,
        /// How many records you hold from before the cursor, as the command told it when it broke off. Without
        /// it a loss before the cursor may stay unseen, and the end says so.
        #[arg(long, requires = "follow")]
        held: Option<u64>,
    },
    /// What opened, closed or gave no answer between two scans, and which hosts of the later answered alike
    /// (their texts are untrusted).
    Compare {
        /// The scanner's name in the configuration.
        remote: String,
        /// The id of the earlier job.
        before: String,
        /// The id of the later job.
        after: String,
    },
    /// Ask a passive program of the arsenal and print its whole answer as one JSON object. `arsenal run`
    /// tells the same while it happens, without the bounds on time and size.
    Lookup {
        /// whois, dig, subfinder, gau or dnstwist.
        tool: String,
        /// A domain, or for whois also an address.
        target: String,
    },
    /// Whether a radio sighting and a network one may be of one device. The score never passes 25 of 100,
    /// and nothing is sent.
    Correlate {
        /// What a radio receiver saw, as JSON with `source`, `simulated`, `clock_error`, `at`, `vendor`
        /// and `model`.
        #[arg(value_parser = object)]
        radio: serde_json::Value,
        /// What a scan saw, with the same fields.
        #[arg(value_parser = object)]
        network: serde_json::Value,
        /// The most seconds that may lie between the two.
        #[arg(long, default_value_t = 30)]
        window: u64,
    },
    /// Follow the scans of a scanner, or one of them, and run Rhai handlers on their events.
    React {
        /// The file that holds the handlers.
        script: PathBuf,
        /// Follow this job to its end. Without it, every job that is open or starts later, until
        /// interrupted.
        #[arg(long)]
        job: Option<String>,
        /// The scanner; left out, it is the only one of the configuration.
        #[arg(long)]
        remote: Option<String>,
        /// Make calls that can change something. Without it they are only recorded.
        #[arg(long)]
        live: bool,
    },
    /// Cases of clients: what was handed over, what is said about it, who reviewed that, and the report.
    Case {
        #[command(subcommand)]
        what: case::Case,
    },
    /// The programs weapon runs on this machine by itself, such as nmap.
    Arsenal {
        #[command(subcommand)]
        what: Arsenal,
    },
    /// Serve the HTTP OpenAPI/Swagger surface.
    Serve,
    /// Serve the MCP stdio surface.
    Mcp,
}

#[derive(Subcommand, Debug)]
enum Arsenal {
    /// The programs, as a Markdown table.
    Tools,
    /// Run one and print what happens, one JSON object a line. An active one runs only inside
    /// the engagement of the configuration, in elevated mode, and needs all three limits.
    Run {
        /// The program's name, as `weapon arsenal tools` shows it.
        tool: String,
        /// IPv4 addresses, for an active program also several with commas between them; for a passive
        /// one also a host name.
        target: String,
        /// TCP ports, such as 80,443,8000-8099.
        #[arg(long, requires_all = ["rate", "seconds"])]
        ports: Option<String>,
        /// Packets per second.
        #[arg(long, requires = "ports")]
        rate: Option<u64>,
        /// The run is stopped after this long.
        #[arg(long, requires = "ports")]
        seconds: Option<u64>,
        /// Addresses to leave out.
        #[arg(long, requires = "ports")]
        exclude: Vec<String>,
        /// Only judge the run and print its command line.
        #[arg(long)]
        plan: bool,
    },
    /// Run a program that works on what you give it, such as jq, and print what happens, one JSON object
    /// a line. It gets no network target, no path and no environment, and nobody reaches it over HTTP, MCP
    /// or Rhai.
    #[command(after_long_help = LOCAL)]
    Local {
        /// The program's name, as `weapon arsenal tools` shows it.
        tool: String,
        /// The values it takes: filter=.name input=people.json.
        #[arg(value_name = "NAME=VALUE", value_parser = pair)]
        given: Vec<(String, String)>,
        /// The run is stopped after this long, and after 60 seconds at the latest.
        #[arg(long, default_value_t = weapon_arsenal::gate::LONGEST)]
        seconds: u64,
        /// Only judge the run and print its command line.
        #[arg(long)]
        plan: bool,
    },
}

/// What the help of `arsenal local` tells last; a test compares it with the catalog.
const LOCAL: &str = "jq takes filter, and may take input, a file (without it, stdin), and as true or \
false: raw-output, raw-input, slurp, null-input, sort-keys and exit-status. It is stopped after 16 MiB of output. \
Its memory has no bound, so a filter can fill that of the machine until its time is over.";

fn pair(text: &str) -> Result<(String, String), String> {
    let (name, value) = text.split_once('=').ok_or("write NAME=VALUE")?;
    Ok((name.into(), value.into()))
}

/// One run of the arsenal. This process only follows it: the same command line is started again
/// as the guard, which judges the run and owns the program.
fn arsenal(
    cfg: &Config,
    asked: &Asked,
    only_plan: bool,
    guarded: bool,
    kept: Option<&Keeping>,
) -> anyhow::Result<()> {
    let audit = log(cfg);
    let word = kept.filter(|_| !guarded).map(|_| Go::awaited(&audit));
    let word = word.transpose().map_err(anyhow::Error::msg)?;
    let caller = kept.map_or("cli", |k| &k.caller);
    let judge = || {
        let (now, vars) = (chrono::Utc::now(), std::env::vars_os());
        let cleared = weapon_arsenal::clear(cfg, audit.clone(), caller, asked, now, vars);
        // What a job's keeper says goes to the one who asked, who may be a caller of the server.
        cleared.map_err(|why| match kept {
            Some(_) => why,
            None => with_file(cfg, why),
        })
    };
    let refuse = |why: &str| audit.refuse("arsenal", caller, json!(asked), why);
    if only_plan {
        let cleared = judge().map_err(anyhow::Error::msg)?;
        say(&serde_json::to_string_pretty(cleared.plan())?);
        return Ok(());
    }
    if asked.given.is_some() && kept.is_some() {
        let why = refuse("a local program runs for nobody but the one at the command line");
        return Err(anyhow::Error::msg(why));
    }
    // Every run may use the whole rate of the engagement, so a program that sends waits for its turn.
    let sends = catalog::get(&asked.tool).is_ok_and(|t| t.mode == Mode::Active);
    let turn = |take: fn(&Path) -> Result<Turn, String>| {
        let turn = sends.then(|| take(&cfg.engagement)).transpose();
        turn.map_err(|why| refuse(&why)).map_err(anyhow::Error::msg)
    };
    // A setting that is lost on the way, or one gained, would make it another run.
    if kept.is_some_and(|k| k.config != fingerprint(cfg)) {
        let why = refuse("the job was asked for with another configuration");
        return Err(anyhow::Error::msg(why));
    }
    if guarded {
        let cleared = judge().map_err(anyhow::Error::msg)?;
        let exit = weapon_flow::guard(cleared, turn(Turn::guard)?).map_err(anyhow::Error::msg)?;
        std::process::exit(exit);
    }
    let mut guard = std::process::Command::new(std::env::current_exe()?);
    guard.arg("--guarded").args(std::env::args_os().skip(1));
    // Judged here too, so that a refusal is told before a turn is taken or a job is made. The guard
    // does not take this word for it.
    if let Some(keeping) = kept.filter(|k| !k.waits) {
        let cleared = judge().map_err(anyhow::Error::msg)?;
        let request = Request {
            created: chrono::Utc::now(),
            caller: caller.into(),
            asked: json!(asked),
            engagement: std::fs::canonicalize(&cfg.engagement).ok(),
            label: keeping.label.clone(),
            plan: planned(cleared.plan(), asked.limits.as_ref()),
            log: json!(null),
        };
        let store = server::jobs(cfg);
        let turn = turn(Turn::first)?;
        let given = word.map_or(Ok(()), Go::given);
        given.map_err(|why| anyhow::Error::msg(refuse(&why)))?;
        let kept = weapon_flow::keep(guard, &audit, &store, &request, turn);
        return kept.map_err(anyhow::Error::msg);
    }
    if sends && !cfg.engagement.is_file() {
        // Judging says what is missing, where a turn could only say that there is no file.
        judge().map_err(anyhow::Error::msg)?;
    }
    let input = match asked.given.is_some() {
        true => {
            let cleared = judge().map_err(anyhow::Error::msg)?;
            let plan = cleared.plan();
            let input = plan.input.as_ref();
            let input = input.map(|named| weapon_flow::input(plan.tool, named));
            input.transpose().map_err(anyhow::Error::msg)?
        }
        false => None,
    };
    let turn = turn(Turn::first)?;
    let exit = match kept {
        Some(_) => weapon_flow::follow_while_asked(guard, &audit, caller, turn, lookup::AT_LAST),
        None => weapon_flow::follow(guard, &audit, caller, turn, input),
    };
    let exit = exit.map_err(anyhow::Error::msg)?;
    std::process::exit(exit)
}

/// End a server. A call to a neighbour may go on in a thread of its own, and nobody waits for that: its
/// end is in the log.
fn leave(done: anyhow::Result<()>) -> ! {
    if let Err(why) = &done {
        eprintln!("Error: {why:?}");
    }
    std::process::exit(done.is_err().into())
}

/// Write an answer. A reader that has gone, as `head` goes after a few lines, is no fault of the command: it ends
/// with the code it would have had.
fn written(mut to: impl Write, text: &str) -> std::io::Result<()> {
    match to.write_all(text.as_bytes()).and_then(|()| to.flush()) {
        Err(why) if why.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        done => done,
    }
}

/// Print the whole answer of a command.
fn print(text: &str) {
    written(std::io::stdout().lock(), text).expect("standard output takes the answer");
}

/// Print JSON. What a scanned host answered can be a part of it, and a terminal obeys some
/// characters that JSON leaves as they are.
fn say(json: &str) {
    print(&weapon_flow::line(json));
}

/// A refusal, for the operator at this command line, with the file of an engagement that has ended.
fn with_file(cfg: &Config, why: String) -> String {
    Engagement::ended_in(&cfg.engagement, &why).unwrap_or(why)
}

fn asked(id: &str, args: &[String], expect: &Option<String>) -> Invoke {
    let (id, args, expect) = (id.into(), args.to_vec(), expect.clone());
    Invoke { id, args, expect }
}

/// A manifest from a file, of a size that no real one reaches.
fn kept_manifest(file: &Path) -> anyhow::Result<serde_json::Value> {
    let named = |why: String| anyhow::anyhow!("{}: {why}", file.display());
    let bytes = weapon_core::definition::bytes_of(file, 64 << 20).map_err(named)?;
    serde_json::from_slice(&bytes).map_err(|e| named(e.to_string()))
}

/// The audit log, with the name of the one who runs this process if they showed it.
fn log(cfg: &Config) -> Audit {
    Audit::new(&cfg.audit_log).by(cfg.me.clone())
}

/// Run an operation of weapon and print its answer.
fn operate(
    cfg: &Config,
    name: &str,
    input: serde_json::Value,
) -> anyhow::Result<serde_json::Value> {
    let answer = answer(cfg, name, input)?;
    say(&serde_json::to_string_pretty(&answer)?);
    Ok(answer)
}

/// The tools of one server, all pages as one.
fn every_tool(cfg: &Config, remote: &str) -> anyhow::Result<serde_json::Value> {
    let page = |after: &serde_json::Value| {
        answer(cfg, "tools", json!({ "remote": remote, "after": after }))
    };
    let mut all = page(&json!(0))?;
    while !all["next"].is_null() {
        let more = page(&all["next"])?;
        if more["contract"] != all["contract"] {
            anyhow::bail!("{remote} changed its tools while they were read; ask once more");
        }
        let tools = more["tools"].as_array().cloned().unwrap_or_default();
        all["tools"].as_array_mut().expect("a list").extend(tools);
        all["next"] = more["next"].clone();
    }
    Ok(all)
}

/// The lines that approve what waits, as they belong into the entry of the server.
fn approving(all: &serde_json::Value) -> String {
    let waits = |t: &&serde_json::Value| t["decision"] == "waits" || t["decision"] == "changed";
    let tools = all["tools"].as_array().into_iter().flatten();
    let tools: Vec<_> = tools.filter(waits).cloned().collect();
    match tools.is_empty() {
        true => "# No tool waits for a decision.".into(),
        false => format!(
            "# Read each line before you keep it; the words after `#` are the server's own.\n[federation.approved]\n{}",
            to_approve(&tools).trim_end()
        ),
    }
}

/// Run an operation of weapon.
fn answer(cfg: &Config, name: &str, input: serde_json::Value) -> anyhow::Result<serde_json::Value> {
    let (audit, caller) = (log(cfg), "cli");
    // Whoever ends the command ends this process too.
    let gone = Default::default();
    let desk = Desk {
        cfg,
        audit,
        caller,
        gone,
        until: None,
    };
    let run = || desk.run(name, input);
    let answer = tokio::task::block_in_place(run).map_err(|why| with_file(cfg, why));
    answer.map_err(anyhow::Error::msg)
}

/// Print each event as a line of JSON until the job is over; how it ended goes to stderr.
fn follow(cfg: &Config, remote: &str, job: &str, from: jobs::Heard) -> anyhow::Result<()> {
    let mut hub = Hub::new(cfg, log(cfg), "cli");
    let table = cfg.job_events(remote).map_err(anyhow::Error::msg)?;
    let mut heard = from;
    let mut read = |cursor| jobs::page(&mut hub, remote, table, job, cursor);
    let mut tell = |events: Vec<Event>, _: &jobs::Heard| {
        let mut out = std::io::stdout().lock();
        events
            .iter()
            .all(|e| write!(out, "{}", weapon_flow::line(&json!(e).to_string())).is_ok())
    };
    let told = jobs::follow_from(&mut heard, &mut read, &mut tell);
    let told = told.and_then(|()| jobs::end(&mut hub, cfg, remote, job, &heard));
    let mut on = format!("--after {}", heard.cursor);
    if let Some(held) = heard.held() {
        on += &format!(" --held {held}");
    }
    let end = told.map_err(|why| anyhow::anyhow!("{why}; go on with {on}"))?;
    if heard.whole {
        say_end(remote, job, &end);
    }
    Ok(())
}

/// How a job ended, on stderr, and where to read what its events did not tell.
fn say_end(remote: &str, job: &str, end: &jobs::End) {
    eprint!("{}", weapon_flow::line(&json!(end).to_string()));
    if end.lost || end.missed > 0 {
        eprintln!("events were lost; `weapon records {remote} {job}` has what the job found");
    } else if end.unsure {
        eprintln!("whether events were lost cannot be known here; `weapon records {remote} {job}` has what the job found");
    }
}

/// What the handlers of this run have come to. A watch has no end but a signal, and that is heard
/// elsewhere.
static REACTED: OnceLock<Told> = OnceLock::new();

/// How many events ran and how many each rule refused, on stderr, once the reaction is over.
fn say_sum() {
    if let Some(told) = REACTED.get() {
        let sum = json!({ "sum": told.sum() }).to_string();
        eprint!("{}", weapon_flow::line(&sum));
    }
}

/// Print each firing as a line of JSON while the job runs, or while any job does.
fn react(
    cfg: &Config,
    script: &str,
    remote: &str,
    job: Option<&str>,
    live: bool,
) -> anyhow::Result<()> {
    let audit = log(cfg);
    let hub = Rc::new(RefCell::new(Hub::new(cfg, audit.clone(), "cli")));
    let table = cfg.job_events(remote).map_err(anyhow::Error::msg)?;
    let mut reactor = Reactor::load(script, hub.clone(), Limits::of(&cfg.script), live, audit)?;
    REACTED.get_or_init(|| reactor.told.clone());
    reactor.loaded.iter().for_each(|text| eprintln!("{text}"));
    let started = Instant::now();
    let Some(job) = job else {
        eprintln!("watching {remote} for jobs; Ctrl-C ends it");
        let mut watch = jobs::Watch::new(cfg, remote).map_err(anyhow::Error::msg)?;
        // A watch has no end of its own, so a reader that has gone ends it.
        let mut tell = |firing| print!("{}", weapon_flow::line(&json!(firing).to_string()));
        let mut rest = |pause| {
            std::thread::sleep(pause);
            true
        };
        let done = watch.react(&*hub, &mut reactor, &mut tell, &mut rest);
        say_sum();
        return done.map_err(anyhow::Error::msg);
    };
    let mut read = |cursor| jobs::page(&mut *hub.borrow_mut(), remote, table, job, cursor);
    let heard = jobs::follow(&mut read, &mut |event| {
        for firing in reactor.dispatch(event, started.elapsed().as_millis() as u64) {
            say(&json!(firing).to_string());
        }
    });
    say_sum();
    let end = heard.and_then(|h| jobs::end(&mut *hub.borrow_mut(), cfg, remote, job, &h));
    say_end(remote, job, &end.map_err(anyhow::Error::msg)?);
    Ok(())
}

/// A script, or an error that names it.
fn script(file: &std::path::Path) -> anyhow::Result<String> {
    std::fs::read_to_string(file).map_err(|e| anyhow::anyhow!("{}: {e}", file.display()))
}

/// `Value` also converts from any text, so clap has to be told to parse it.
fn object(text: &str) -> Result<serde_json::Value, serde_json::Error> {
    serde_json::from_str::<serde_json::Map<_, _>>(text).map(serde_json::Value::Object)
}

fn keeping(text: &str) -> Result<Keeping, serde_json::Error> {
    serde_json::from_str(text)
}

/// Every active program of the arsenal is a server that a `[[federation]]` entry may name.
fn add_locals(cfg: &mut Config, cli: &Cli) -> anyhow::Result<()> {
    let mut args = Vec::new();
    for (name, path) in [("--config", &cli.config), ("--root", &cli.root)] {
        if let Some(path) = path {
            args.extend([name.into(), std::path::absolute(path)?.into_os_string()]);
        }
    }
    let again = Again {
        program: std::env::current_exe()?,
        args,
        vars: std::env::vars_os().collect(),
        counted: Arc::default(),
    };
    let run = again.clone();
    cfg.asks = Lookups::new(Arc::new(move |question| {
        lookup::look_up(&run, question, lookup::LONGEST)
    }))
    .finding(Arc::new(|| {
        let mut all = weapon_arsenal::programs(std::env::vars_os());
        all.extend(document::programs(std::env::vars_os()));
        all
    }))
    .reading(Arc::new(|reading| {
        let longest = std::time::Duration::from_secs(reading.document.seconds);
        document::read(std::env::vars_os(), reading, longest)
    }));
    for tool in catalog::TOOLS.iter().filter(|t| t.mode == Mode::Active) {
        let (own, again) = (cfg.clone(), again.clone());
        let open = move |_: &RemoteMcp, caller: &str, audit: &Audit| {
            let what = What::Program(tool);
            let server = Server::new(what, own.clone(), caller, again.clone(), audit.clone());
            Ok(Box::new(server) as Box<dyn Transport>)
        };
        cfg.locals.add(tool.id, Arc::new(open));
    }
    // It starts the others, so it is made of a configuration that knows them.
    let own = cfg.clone();
    let open = move |entry: &RemoteMcp, caller: &str, audit: &Audit| {
        let (name, steps) = (entry.name.clone(), entry.steps.clone());
        let server = Server::new(
            What::Flow { name, steps },
            own.clone(),
            caller,
            again.clone(),
            audit.clone(),
        );
        Ok(Box::new(server) as Box<dyn Transport>)
    };
    cfg.locals.add("flow", Arc::new(open));
    Ok(())
}

fn load_config(cli: &Cli) -> anyhow::Result<Config> {
    let mut cfg = Config::load(cli.config.as_deref())?;
    if let Some(root) = &cli.root {
        cfg.root = weapon_core::config::expand_tilde(root);
    }
    Ok(cfg)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // MCP speaks JSON-RPC on stdout; keep logs on stderr only.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "weapon=info,weapon_core=info".into()),
        )
        .init();

    let mut cfg = load_config(&cli)?;
    // A server asks each caller; its own user is not the one who works there.
    if !matches!(cli.command, Command::Serve) {
        cfg.me = cfg.myself().map_err(anyhow::Error::msg)?;
    }
    add_locals(&mut cfg, &cli)?;
    let programs = cfg.programs.clone();
    #[cfg(unix)]
    {
        // The arsenal and the process that keeps a flow hear signals themselves, and join no program. A
        // server hears them too, and ends its programs with all else that it runs.
        let hears = matches!(
            cli.command,
            Command::Arsenal { .. } | Command::Serve | Command::Mcp
        );
        let joined = cfg.federation.iter().any(|e| !e.command.is_empty());
        let has_to_end = joined || matches!(cli.command, Command::React { .. });
        if !hears && cli.kept.is_none() && has_to_end {
            end_when_told(&programs)?;
        }
    }
    let done = work(cli, cfg).await;
    tokio::task::block_in_place(|| programs.end());
    done
}

/// A signal ends weapon as it always does, but its joined programs end first, each with its line in the
/// log, and a reaction says what it came to. SIGHUP is left alone, because `nohup` says by it that weapon stays.
#[cfg(unix)]
fn end_when_told(programs: &weapon_core::program::Programs) -> std::io::Result<()> {
    use tokio::signal::unix::{signal, SignalKind};
    for kind in [SignalKind::interrupt(), SignalKind::terminate()] {
        let (mut told, programs) = (signal(kind)?, programs.clone());
        tokio::spawn(async move {
            told.recv().await;
            tokio::task::block_in_place(|| programs.end());
            say_sum();
            std::process::exit(128 + kind.as_raw_value());
        });
    }
    Ok(())
}

async fn work(cli: Cli, cfg: Config) -> anyhow::Result<()> {
    // What writes nothing to the log needs no safe place for it. A refusal is written.
    let silent = match &cli.command {
        Command::Discover | Command::List { .. } | Command::Describe { .. } => {
            cfg.may_look().is_ok()
        }
        Command::Openapi | Command::Summary | Command::Functions => true,
        Command::Rhai { check: true, .. } => true,
        Command::Arsenal {
            what: Arsenal::Tools,
        } => true,
        _ => false,
    };
    if !silent {
        cfg.log_stays().map_err(anyhow::Error::msg)?;
    }
    let look = match &cli.command {
        Command::Discover | Command::List { .. } => Some("list"),
        Command::Describe { .. } => Some("describe"),
        _ => None,
    };
    if let Some(asked) = look {
        let why = |why: String| log(&cfg).refuse(asked, "cli", json!({}), why);
        cfg.may_look().map_err(why).map_err(anyhow::Error::msg)?;
    }

    let runs = match &cli.command {
        Command::Invoke { id, args, expect } => Some(("invoke", json!(asked(id, args, expect)))),
        Command::Rhai { file, check: false } => Some(("rhai", json!({ "file": file }))),
        _ => None,
    };
    if let Some((asked, detail)) = runs {
        let why = |why: String| log(&cfg).refuse(asked, "cli", detail, why);
        cfg.may_run().map_err(why).map_err(anyhow::Error::msg)?;
    }

    match (cfg.has_root(), &cli.command) {
        (
            Err(why),
            Command::Discover
            | Command::List { .. }
            | Command::Describe { .. }
            | Command::Invoke { .. },
        ) => anyhow::bail!(why),
        (Err(why), Command::Rhai { check: false, .. } | Command::Serve | Command::Mcp) => {
            tracing::warn!("{why}")
        }
        _ => {}
    }

    match cli.command {
        Command::Discover => {
            let reg = Registry::discover(&cfg);
            say(&serde_json::to_string_pretty(reg.all())?);
        }
        Command::Openapi => {
            let doc = openapi::document(env!("CARGO_PKG_VERSION"));
            say(&serde_json::to_string_pretty(&doc)?);
        }
        Command::Describe { id } => {
            let reg = Registry::discover(&cfg);
            let found = reg.get(&id);
            let found = found.ok_or_else(|| anyhow::Error::msg(unknown(&id)))?;
            print(&format!("{}\n", serde_json::to_string_pretty(found)?));
        }
        Command::Summary => {
            let told = app::AppState::new(cfg).summary().await;
            print(&format!("{}\n", serde_json::to_string_pretty(&told)?));
        }
        Command::Functions => {
            let all = serde_json::to_string_pretty(&rhai_engine::FUNCTIONS)?;
            print(&format!("{all}\n"));
        }
        Command::List { query, kind, tag } => {
            // The list shows no danger, so none is judged for it.
            let reg = Registry::names(&cfg);
            let filter = weapon_core::registry::Filter { kind, tag, query };
            let rows = reg.list(&filter).into_iter();
            let rows = rows.map(|c| format!("{:<40}  {:<13}  {}\n", c.id, c.kind.word(), c.name));
            print(&rows.collect::<String>());
        }
        Command::Manifest => {
            operate(&cfg, "manifest", json!({}))?;
        }
        Command::Providers => {
            operate(&cfg, "providers", json!({}))?;
        }
        Command::Drift { before, after } => {
            let mut input = json!({ "before": kept_manifest(&before)? });
            if let Some(after) = after {
                input["after"] = kept_manifest(&after)?;
            }
            operate(&cfg, "drift", input)?;
        }
        Command::Invoke { id, args, expect } => {
            let reg = Registry::discover(&cfg);
            let (audit, asked) = (log(&cfg), asked(&id, &args, &expect));
            let detail = json!(asked);
            // Whoever types the command has a shell already; exec mode still has to be on.
            let (reg, shell) = (Arc::new(reg), cfg.operators_shell());
            let call = match reg.judge(&cfg.modes, &asked, shell.as_ref()) {
                Ok(call) => call,
                Err(why) => anyhow::bail!(audit.refuse("invoke", "cli", detail, why)),
            };
            let begun = audit.begin(Start::Invoke, "cli", call.logged(detail))?;
            let result = match call {
                Call::Program(program) => begun.around(|with| program.run(with))?,
                Call::Script(saved) => {
                    let by = rhai_engine::By::new("cli");
                    let told = rhai_engine::run_saved(&cfg, reg.clone(), audit, &saved, by, begun)?;
                    say(&serde_json::to_string_pretty(&told)?);
                    return Ok(());
                }
            };
            say(&serde_json::to_string_pretty(&result)?);
            if !result.success() {
                std::process::exit(result.exit.unwrap_or(1));
            }
        }
        Command::Rhai { file, check } => {
            let script = script(&file)?;
            if check {
                let fault = rhai_engine::check(&cfg.script, &script, Arc::default());
                return fault.map_or(Ok(()), |f| Err(anyhow::Error::msg(f.message)));
            }
            let reg = Arc::new(Registry::discover(&cfg));
            let audit = log(&cfg);
            // What it prints goes to stderr while it runs, so that stdout holds the value alone.
            let show = |event| {
                if let rhai_engine::Event::Print { text } = event {
                    eprintln!("{text}");
                }
            };
            let by = rhai_engine::By {
                shell: cfg.operators_shell(),
                ..rhai_engine::By::new("cli")
            };
            let end = rhai_engine::run(&cfg, reg, audit, &script, by, show);
            let value = end.map_err(|e| anyhow::anyhow!("rhai error: {}", e.message))?;
            print(&format!("{value}\n"));
        }
        Command::Tools { remote, approve } => {
            let told = every_tool(&cfg, &remote)?;
            match approve {
                true => say(&approving(&told)),
                false => say(&serde_json::to_string_pretty(&told)?),
            }
        }
        Command::FindTools {
            words,
            remote,
            all,
            after,
        } => {
            let input =
                json!({ "words": words.join(" "), "remote": remote, "all": all, "after": after });
            operate(&cfg, "find_tools", input)?;
        }
        Command::ReadTools { tools } => {
            operate(&cfg, "read_tools", json!({ "tools": tools }))?;
        }
        Command::Call { remote, tool, json } => {
            let input = json!({ "remote": remote, "tool": tool, "args": json });
            operate(&cfg, "call", input)?;
        }
        Command::Scan {
            remote,
            action,
            plan,
        } => {
            if let Some(keeping) = &cli.kept {
                let mut guard = std::process::Command::new(std::env::current_exe()?);
                guard.arg("--guarded").args(std::env::args_os().skip(1));
                let keep = || match cli.guarded {
                    true => {
                        weapon_flow::flow::guard(&cfg, keeping, std::io::stdin(), std::io::stdout())
                    }
                    false => {
                        let audit = log(&cfg);
                        let word = Go::awaited(&audit)?;
                        weapon_flow::flow::keep(
                            &cfg,
                            &audit,
                            (guard, word),
                            keeping,
                            &remote,
                            action,
                        )
                    }
                };
                return tokio::task::block_in_place(keep).map_err(anyhow::Error::msg);
            }
            let input = json!({ "remote": remote, "action": action, "plan": plan });
            operate(&cfg, "scan", input)?;
        }
        Command::Jobs { remote } => {
            operate(&cfg, "jobs", json!({ "remote": remote }))?;
        }
        Command::Stop { remote, job } => {
            operate(&cfg, "stop", json!({ "remote": remote, "job": job }))?;
        }
        Command::Records {
            remote,
            job,
            offset,
        } => {
            let input = json!({ "remote": remote, "job": job, "offset": offset });
            operate(&cfg, "records", input)?;
        }
        Command::Engagement => drop(operate(&cfg, "engagement", json!({}))?),
        Command::Audit {
            witness, signed, ..
        } if witness || signed.is_some() => {
            let (statement, signature) = case::signed(signed).map_err(anyhow::Error::msg)?;
            let input = json!({ "statement": statement, "signature": signature });
            let told = operate(&cfg, "witness", input)?;
            let all = told["witnesses"].as_array().into_iter().flatten();
            if all.into_iter().any(|one| one["error"].is_string()) {
                std::process::exit(1);
            }
        }
        Command::Audit { hash, line, .. } => {
            let told = operate(&cfg, "audit", json!({ "hash": hash, "line": line }))?;
            if told["state"] == "broken" || told["noted"]["held"] == false {
                std::process::exit(1);
            }
            if told["state"] == "none" || told["cut"]["count"] != 0 {
                std::process::exit(3);
            }
        }
        Command::Events {
            remote,
            job,
            after,
            follow: true,
            held,
        } => {
            let from = jobs::Heard::holding(after, held);
            tokio::task::block_in_place(|| follow(&cfg, &remote, &job, from))?
        }
        Command::Events {
            remote, job, after, ..
        } => {
            let input = json!({ "remote": remote, "job": job, "after": after });
            operate(&cfg, "events", input)?;
        }
        Command::Compare {
            remote,
            before,
            after,
        } => {
            let input = json!({ "remote": remote, "before": before, "after": after });
            operate(&cfg, "compare", input)?;
        }
        Command::Lookup { tool, target } => {
            operate(&cfg, "lookup", json!({ "tool": tool, "target": target }))?;
        }
        Command::Correlate {
            radio,
            network,
            window,
        } => {
            let input = json!({ "radio": radio, "network": network, "window": window });
            operate(&cfg, "correlate", input)?;
        }
        Command::Library { name, questions } => {
            let input = json!({ "name": name, "questions": questions });
            operate(&cfg, "library", input)?;
        }
        Command::React {
            script,
            job,
            remote,
            live,
        } => {
            let script = self::script(&script)?;
            let remote = match &remote {
                Some(named) => named,
                None => cfg.only_scanner().map_err(anyhow::Error::msg)?,
            };
            let react = || react(&cfg, &script, remote, job.as_deref(), live);
            let done = tokio::task::block_in_place(|| rhai_engine::on_its_stack(react));
            done.map_err(anyhow::Error::msg)??;
        }
        Command::Case { what } => {
            let to = match &what {
                case::Case::Report { to, .. } => to.clone(),
                _ => None,
            };
            let (name, input) = what.asked().map_err(anyhow::Error::msg)?;
            let told = operate(&cfg, name, input)?;
            let export = to.map_or(Ok(()), |to| case::export(&told, &to));
            export.map_err(anyhow::Error::msg)?;
        }
        Command::Arsenal { what } => match what {
            Arsenal::Tools => print(&catalog::table()),
            Arsenal::Run {
                tool,
                target,
                ports,
                rate,
                seconds,
                exclude,
                plan,
            } => {
                let limits = ports.zip(rate).zip(seconds);
                let limits = limits.map(|((ports, rate), seconds)| weapon_arsenal::Limits {
                    ports,
                    rate,
                    seconds,
                    exclude,
                });
                let asked = Asked {
                    tool,
                    target,
                    limits,
                    given: None,
                };
                arsenal(&cfg, &asked, plan, cli.guarded, cli.kept.as_ref())?;
            }
            Arsenal::Local {
                tool,
                given: values,
                seconds,
                plan,
            } => {
                let asked = Asked {
                    tool,
                    target: String::new(),
                    limits: None,
                    given: Some(weapon_arsenal::Values { values, seconds }),
                };
                arsenal(&cfg, &asked, plan, cli.guarded, cli.kept.as_ref())?;
            }
        },
        Command::Serve => {
            let listener = tokio::net::TcpListener::bind(&cfg.bind).await;
            let listener = listener.map_err(|e| {
                anyhow::anyhow!("{}: {e}; WEAPON_BIND names another address", cfg.bind)
            })?;
            let programs = cfg.programs.clone();
            let done = http::serve_on(cfg, listener, app::told_to_stop()).await;
            tokio::task::block_in_place(|| programs.end());
            leave(done);
        }
        Command::Mcp => {
            let state = app::AppState::new(cfg);
            tracing::info!(
                capabilities = state.registry().await.len(),
                "MCP stdio ready"
            );
            let work = async {
                let done = mcp::run(state.clone(), tokio::io::stdin(), tokio::io::stdout()).await;
                // What was cancelled, or lost its reader, may still run, and has its end before weapon goes.
                state.idle().await;
                done
            };
            let done = state.until_told(work, app::told_to_stop()).await;
            leave(done.unwrap_or(Ok(())));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// The commands and arguments, at every depth, whose help says nothing.
    fn silent(command: &clap::Command, path: &str) -> Vec<String> {
        let path = format!("{path} {}", command.get_name());
        let own = command.get_about().is_none().then(|| path.clone());
        let open = command.get_arguments().filter(|a| !a.is_hide_set());
        let open = open.filter(|a| a.get_help().is_none());
        let open = open.map(|a| format!("{path} {}", a.get_id()));
        let below = command.get_subcommands().flat_map(|c| silent(c, &path));
        own.into_iter().chain(open).chain(below).collect()
    }

    /// A full disk is a fault, and a reader that has gone is none.
    #[test]
    fn only_a_reader_that_has_gone_is_no_fault() {
        struct Fails(std::io::ErrorKind);
        impl Write for Fails {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(self.0.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let fails = |kind| {
            let mut to = Fails(kind);
            to.flush().and_then(|()| written(to, "an answer"))
        };
        assert!(fails(std::io::ErrorKind::BrokenPipe).is_ok());
        assert!(fails(std::io::ErrorKind::StorageFull).is_err());
        let mut kept = Vec::new();
        written(&mut kept, "an answer").unwrap();
        assert_eq!(kept, b"an answer");
    }

    #[test]
    fn the_help_names_every_value_of_a_local_program() {
        let local = catalog::TOOLS.iter().filter(|t| t.mode == Mode::Local);
        for tool in local {
            assert!(LOCAL.contains(tool.id));
            let schema = tool.schema();
            for name in schema["properties"].as_object().unwrap().keys() {
                assert!(LOCAL.contains(name), "{name}");
            }
        }
    }

    #[test]
    fn every_command_and_argument_says_what_it_is() {
        assert_eq!(silent(&Cli::command(), ""), Vec::<String>::new());
    }
}
