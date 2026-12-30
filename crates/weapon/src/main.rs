//! weapon: a penetration testing tool that drives standard and custom tools as one.

mod app;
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
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use clap::{Parser, Subcommand};
use serde_json::json;
use weapon_arsenal::Asked;
use weapon_core::audit::Audit;
use weapon_core::capability::CapabilityKind;
use weapon_core::jobs;
use weapon_core::operations::Desk;
use weapon_core::reactor::{Event, Limits, Reactor};
use weapon_core::registry::Call;
use weapon_core::remote::Hub;
use weapon_core::rhai_engine;
use weapon_core::rhai_room::with_room;
use weapon_core::{Config, Registry};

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
    Describe { id: String },
    /// The active modes and, in introspect mode, how many capabilities of each kind there are.
    Summary,
    /// The functions weapon gives to a Rhai script, as JSON.
    Functions,
    /// Invoke a capability by id.
    Invoke {
        id: String,
        /// Extra arguments passed through to the capability.
        args: Vec<String>,
    },
    /// Run a Rhai pipeline script from a file.
    Rhai {
        file: PathBuf,
        /// Only say whether the script parses; exit 1 with the place when it does not.
        #[arg(long)]
        check: bool,
    },
    /// List the tools of a federated MCP server.
    Tools { remote: String },
    /// Call a tool of a federated MCP server.
    Call {
        remote: String,
        tool: String,
        /// The tool's arguments, as a JSON object.
        #[arg(default_value = "{}", value_parser = object)]
        json: serde_json::Value,
    },
    /// Run one scan through a federated scanner, inside the engagement of the configuration.
    Scan {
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
        name: String,
        #[arg(value_parser = object)]
        questions: Vec<serde_json::Value>,
    },
    /// The jobs a scanner lists, in its order, and which of them are not over.
    Jobs { remote: String },
    /// One page of what a job found, also of an old job whose events the scanner forgot (its texts
    /// are untrusted).
    Records {
        remote: String,
        job: String,
        #[arg(long, default_value_t = 0)]
        offset: u64,
    },
    /// The engagement in force: what it grants and until when, or why there is none.
    Engagement,
    /// Ask a scanner to cancel a job, and tell the state it then says; the job is over only when
    /// it says so.
    Stop { remote: String, job: String },
    /// One page of what a scan found, after a cursor; with --follow every event until the job is
    /// over, one line of JSON each.
    Events {
        remote: String,
        job: String,
        #[arg(long, default_value_t = 0)]
        after: u64,
        #[arg(long)]
        follow: bool,
    },
    /// What opened and closed between two scans, and which hosts of the later answered alike
    /// (their texts are untrusted).
    Compare {
        remote: String,
        /// The id of the earlier job.
        before: String,
        /// The id of the later job.
        after: String,
    },
    /// Follow the scans of a scanner, or one of them, and run Rhai handlers on their events.
    React {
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
        tool: String,
        /// IPv4 addresses; for a passive program also a host name.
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
}

/// One run of the arsenal. This process only follows it: the same command line is started again
/// as the guard, which judges the run and owns the program.
fn arsenal(cfg: &Config, asked: &Asked, only_plan: bool, guarded: bool) -> anyhow::Result<()> {
    let audit = Audit::new(&cfg.audit_log);
    if !only_plan && !guarded {
        let mut guard = std::process::Command::new(std::env::current_exe()?);
        guard.arg("--guarded").args(std::env::args_os().skip(1));
        let exit = weapon_flow::follow(guard, &audit, "cli").map_err(anyhow::Error::msg)?;
        std::process::exit(exit);
    }
    let (now, vars) = (chrono::Utc::now(), std::env::vars_os());
    let cleared =
        weapon_arsenal::clear(cfg, audit, "cli", asked, now, vars).map_err(anyhow::Error::msg)?;
    if only_plan {
        println!("{}", serde_json::to_string_pretty(cleared.plan())?);
        return Ok(());
    }
    std::process::exit(weapon_flow::guard(cleared).map_err(anyhow::Error::msg)?)
}

/// Run an operation of weapon and print its answer.
fn operate(cfg: &Config, name: &str, input: serde_json::Value) -> anyhow::Result<()> {
    let (audit, caller) = (Audit::new(&cfg.audit_log), "cli");
    // Whoever ends the command ends this process too.
    let gone = Default::default();
    let desk = Desk {
        cfg,
        audit,
        caller,
        gone,
    };
    let run = || desk.run(name, input);
    let answer = tokio::task::block_in_place(run).map_err(anyhow::Error::msg)?;
    println!("{}", serde_json::to_string_pretty(&answer)?);
    Ok(())
}

/// Print each event as a line of JSON until the job is over; how it ended goes to stderr.
fn follow(cfg: &Config, remote: &str, job: &str, after: u64) -> anyhow::Result<()> {
    let mut hub = Hub::new(cfg, Audit::new(&cfg.audit_log), "cli");
    let table = cfg.job_events(remote).map_err(anyhow::Error::msg)?;
    let mut heard = jobs::Heard::after(after);
    let mut read = |cursor| jobs::page(&mut hub, remote, table, job, cursor);
    let mut tell = |events: Vec<Event>, _| {
        let mut out = std::io::stdout().lock();
        events.iter().all(|e| writeln!(out, "{}", json!(e)).is_ok())
    };
    let told = jobs::follow_from(&mut heard, &mut read, &mut tell);
    let told = told.and_then(|()| jobs::end(&mut hub, cfg, remote, job, &heard));
    let after = heard.cursor;
    let end = told.map_err(|why| anyhow::anyhow!("{why}; go on with --after {after}"))?;
    if heard.whole {
        say_end(remote, job, &end);
    }
    Ok(())
}

/// How a job ended, on stderr, and where to read what its events did not tell.
fn say_end(remote: &str, job: &str, end: &jobs::End) {
    eprintln!("{}", json!(end));
    if end.lost || end.missed > 0 {
        eprintln!("events were lost; `weapon records {remote} {job}` has what the job found");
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
    let audit = Audit::new(&cfg.audit_log);
    let hub = Rc::new(RefCell::new(Hub::new(cfg, audit.clone(), "cli")));
    let table = cfg.job_events(remote).map_err(anyhow::Error::msg)?;
    let mut reactor = Reactor::load(script, hub.clone(), Limits::of(&cfg.script), live, audit)?;
    reactor.loaded.iter().for_each(|text| eprintln!("{text}"));
    let started = Instant::now();
    let Some(job) = job else {
        eprintln!("watching {remote} for jobs; Ctrl-C ends it");
        let mut watch = jobs::Watch::new(cfg, remote).map_err(anyhow::Error::msg)?;
        let mut tell = |firing| println!("{}", json!(firing));
        let mut rest = |pause| {
            std::thread::sleep(pause);
            true
        };
        let done = watch.react(&*hub, &mut reactor, &mut tell, &mut rest);
        return done.map_err(anyhow::Error::msg);
    };
    let mut read = |cursor| jobs::page(&mut *hub.borrow_mut(), remote, table, job, cursor);
    let heard = jobs::follow(&mut read, &mut |event| {
        for firing in reactor.dispatch(event, started.elapsed().as_millis() as u64) {
            println!("{}", json!(firing));
        }
    });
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

    let cfg = load_config(&cli)?;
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
        let why = |why: String| Audit::new(&cfg.audit_log).refuse(asked, "cli", json!({}), why);
        cfg.may_look().map_err(why).map_err(anyhow::Error::msg)?;
        if !cfg.root.is_dir() {
            let root = cfg.root.display();
            eprintln!("weapon: there is no folder {root}; name yours with --root");
        }
    }

    let runs = match &cli.command {
        Command::Invoke { id, args } => Some(("invoke", json!({ "id": id, "args": args }))),
        Command::Rhai { file, check: false } => Some(("rhai", json!({ "file": file }))),
        _ => None,
    };
    if let Some((asked, detail)) = runs {
        let why = |why: String| Audit::new(&cfg.audit_log).refuse(asked, "cli", detail, why);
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
            println!("{}", serde_json::to_string_pretty(reg.all())?);
        }
        Command::Openapi => {
            let doc = openapi::document(env!("CARGO_PKG_VERSION"));
            println!("{}", serde_json::to_string_pretty(&doc)?);
        }
        Command::Describe { id } => {
            let reg = Registry::discover(&cfg);
            let found = reg.get(&id);
            let found = found.ok_or_else(|| anyhow::anyhow!("unknown capability: {id}"))?;
            println!("{}", serde_json::to_string_pretty(found)?);
        }
        Command::Summary => {
            let told = app::AppState::new(cfg).summary().await;
            println!("{}", serde_json::to_string_pretty(&told)?);
        }
        Command::Functions => {
            println!("{}", serde_json::to_string_pretty(&rhai_engine::FUNCTIONS)?);
        }
        Command::List { query, kind, tag } => {
            let reg = Registry::discover(&cfg);
            let filter = weapon_core::registry::Filter { kind, tag, query };
            for c in reg.list(&filter) {
                println!("{:<40}  {:<13}  {}", c.id, c.kind.word(), c.name);
            }
        }
        Command::Invoke { id, args } => {
            let reg = Registry::discover(&cfg);
            let (audit, detail) = (
                Audit::new(&cfg.audit_log),
                json!({ "id": id, "args": args }),
            );
            // Whoever types the command has a shell already; exec mode still has to be on.
            let (reg, shell) = (Arc::new(reg), cfg.operators_shell());
            let call = match reg.judge(&cfg.modes, &id, &args, shell.as_ref()) {
                Ok(call) => call,
                Err(why) => anyhow::bail!(audit.refuse("invoke", "cli", detail, why)),
            };
            audit.write("invoke", "cli", detail)?;
            let result = match call {
                Call::Program(program) => program.run()?,
                Call::Script(saved) => {
                    let by = rhai_engine::By::new("cli");
                    let told = rhai_engine::run_saved(&cfg, reg.clone(), audit, saved, &args, by)?;
                    println!("{}", serde_json::to_string_pretty(&told)?);
                    return Ok(());
                }
            };
            println!("{}", serde_json::to_string_pretty(&result)?);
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
            let audit = Audit::new(&cfg.audit_log);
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
            println!(
                "{}",
                end.map_err(|e| anyhow::anyhow!("rhai error: {}", e.message))?
            );
        }
        Command::Tools { remote } => operate(&cfg, "tools", json!({ "remote": remote }))?,
        Command::Call { remote, tool, json } => {
            let input = json!({ "remote": remote, "tool": tool, "args": json });
            operate(&cfg, "call", input)?;
        }
        Command::Scan {
            remote,
            action,
            plan,
        } => {
            let input = json!({ "remote": remote, "action": action, "plan": plan });
            operate(&cfg, "scan", input)?;
        }
        Command::Jobs { remote } => operate(&cfg, "jobs", json!({ "remote": remote }))?,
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
        Command::Engagement => operate(&cfg, "engagement", json!({}))?,
        Command::Events {
            remote,
            job,
            after,
            follow: true,
        } => tokio::task::block_in_place(|| follow(&cfg, &remote, &job, after))?,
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
            let room = || with_room(cfg.script.items.get(), react);
            tokio::task::block_in_place(room).map_err(anyhow::Error::msg)??;
        }
        Command::Arsenal { what } => match what {
            Arsenal::Tools => print!("{}", weapon_arsenal::catalog::table()),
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
                };
                arsenal(&cfg, &asked, plan, cli.guarded)?;
            }
        },
        Command::Serve => {
            let listener = tokio::net::TcpListener::bind(&cfg.bind).await;
            let listener = listener.map_err(|e| {
                anyhow::anyhow!("{}: {e}; WEAPON_BIND names another address", cfg.bind)
            })?;
            http::serve_on(cfg, listener, std::future::pending::<()>()).await?;
        }
        Command::Mcp => {
            let state = app::AppState::new(cfg);
            tracing::info!(
                capabilities = state.registry().await.len(),
                "MCP stdio ready"
            );
            mcp::run(state, tokio::io::stdin(), tokio::io::stdout()).await?;
        }
    }
    Ok(())
}
