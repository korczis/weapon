//! weapon: a penetration testing tool that drives standard and custom tools as one.

mod app;
mod door;
mod editor;
mod http;
mod live;
mod mcp;
mod openapi;
mod token;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use clap::{Parser, Subcommand};
use serde_json::json;
use weapon_core::audit::Audit;
use weapon_core::jobs;
use weapon_core::operations::Desk;
use weapon_core::reactor::{Limits, Reactor};
use weapon_core::remote::Hub;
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
    },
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
    /// One page of what a scan found, after a cursor.
    Events {
        remote: String,
        job: String,
        #[arg(long, default_value_t = 0)]
        after: u64,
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
    /// Serve the HTTP OpenAPI/Swagger surface.
    Serve,
    /// Serve the MCP stdio surface.
    Mcp,
}

/// Run an operation of weapon and print its answer.
fn operate(cfg: &Config, name: &str, input: serde_json::Value) -> anyhow::Result<()> {
    let (audit, caller) = (Audit::new(&cfg.audit_log), "cli");
    let run = || Desk { cfg, audit, caller }.run(name, input);
    let answer = tokio::task::block_in_place(run).map_err(anyhow::Error::msg)?;
    println!("{}", serde_json::to_string_pretty(&answer)?);
    Ok(())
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
    let mut reactor = Reactor::load(script, hub.clone(), Limits::default(), live, audit)?;
    let started = Instant::now();
    let Some(job) = job else {
        eprintln!("watching {remote} for jobs; Ctrl-C ends it");
        let mut watch = jobs::Watch::new(cfg, remote).map_err(anyhow::Error::msg)?;
        loop {
            let step = watch.step(&mut *hub.borrow_mut());
            let step = step.map_err(anyhow::Error::msg)?;
            for event in step.events {
                let firings = reactor.dispatch(event, started.elapsed().as_millis() as u64);
                watch.caused(&firings);
                for firing in firings {
                    println!("{}", json!(firing));
                }
            }
            std::thread::sleep(step.pause);
        }
    };
    let read = |cursor| jobs::page(&mut *hub.borrow_mut(), remote, table, job, cursor);
    jobs::follow(remote, job, read, |event| {
        for firing in reactor.dispatch(event, started.elapsed().as_millis() as u64) {
            println!("{}", json!(firing));
        }
    })
    .map_err(anyhow::Error::msg)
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
        Command::Discover | Command::List { .. } => cfg.may_look().is_ok(),
        Command::Openapi | Command::Rhai { check: true, .. } => true,
        _ => false,
    };
    if !silent {
        cfg.log_stays().map_err(anyhow::Error::msg)?;
    }
    if let Command::Discover | Command::List { .. } = &cli.command {
        let why = |why: String| Audit::new(&cfg.audit_log).refuse("list", "cli", json!({}), why);
        cfg.may_look().map_err(why).map_err(anyhow::Error::msg)?;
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
        (Err(why), Command::Discover | Command::List { .. } | Command::Invoke { .. }) => {
            anyhow::bail!(why)
        }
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
        Command::List { query } => {
            let reg = Registry::discover(&cfg);
            let filter = weapon_core::registry::Filter {
                query,
                ..Default::default()
            };
            for c in reg.list(&filter) {
                println!("{:<40}  {:<12}  {}", c.id, format!("{:?}", c.kind), c.name);
            }
        }
        Command::Invoke { id, args } => {
            let reg = Registry::discover(&cfg);
            let (audit, detail) = (
                Audit::new(&cfg.audit_log),
                json!({ "id": id, "args": args }),
            );
            if let Err(why) = reg.permitted(&cfg.modes, &id) {
                anyhow::bail!(audit.refuse("invoke", "cli", detail, why));
            }
            audit.write("invoke", "cli", detail)?;
            let result = reg.invoke(&cfg.modes, &id, &args)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
            if !result.success() {
                std::process::exit(result.exit.unwrap_or(1));
            }
        }
        Command::Rhai { file, check } => {
            let script = script(&file)?;
            if check {
                let fault = weapon_core::rhai_engine::check(&script);
                return fault.map_or(Ok(()), |f| Err(anyhow::Error::msg(f.message)));
            }
            let reg = Arc::new(Registry::discover(&cfg));
            let audit = Audit::new(&cfg.audit_log);
            let out = weapon_core::rhai_engine::run_script(&cfg, reg, audit, &script, "cli")?;
            println!("{out}");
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
        Command::Events { remote, job, after } => {
            let input = json!({ "remote": remote, "job": job, "after": after });
            operate(&cfg, "events", input)?;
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
            tokio::task::block_in_place(|| react(&cfg, &script, remote, job.as_deref(), live))?;
        }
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
