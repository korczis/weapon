//! weapon: a penetration testing tool that drives standard and custom tools as one.

mod app;
mod door;
mod editor;
mod http;
mod live;
mod mcp;
mod openapi;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use clap::{Parser, Subcommand};
use weapon_core::audit::Audit;
use weapon_core::engagement::{Action, Engagement};
use weapon_core::library::Library;
use weapon_core::masscan;
use weapon_core::reactor::{Limits, Reactor};
use weapon_core::remote::{Caller, Hub};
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
        #[arg(long, default_value = "{}", value_parser = object)]
        json: serde_json::Value,
    },
    /// Run one scan through a federated scanner, inside the engagement of the configuration.
    Scan {
        remote: String,
        /// {"targets":[..],"ports":"80,443","rate":100,"seconds":60,"exclude":[..],"offline":true}
        #[arg(value_parser = action)]
        action: Action,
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
    /// Follow a masscan job and run Rhai handlers on its events.
    React {
        script: PathBuf,
        #[arg(long)]
        job: String,
        #[arg(long, default_value = "masscan")]
        remote: String,
        /// Make calls that can change something. Without it they are only recorded.
        #[arg(long)]
        live: bool,
    },
    /// Serve the HTTP OpenAPI/Swagger surface.
    Serve,
    /// Serve the MCP stdio surface.
    Mcp,
}

fn hub(cfg: &Config) -> Hub {
    Hub::new(cfg, Audit::new(&cfg.audit_log), "cli")
}

/// Print each firing as a line of JSON while the job runs.
fn react(cfg: &Config, script: &str, remote: &str, job: &str, live: bool) -> anyhow::Result<()> {
    let hub = Rc::new(RefCell::new(hub(cfg)));
    let audit = Audit::new(&cfg.audit_log);
    let mut reactor = Reactor::load(script, hub.clone(), Limits::default(), live, audit)?;
    let started = Instant::now();
    let read = |cursor| masscan::page(&mut *hub.borrow_mut(), remote, job, cursor);
    masscan::follow(remote, job, read, |event| {
        for firing in reactor.dispatch(event, started.elapsed().as_millis() as u64) {
            println!("{}", serde_json::json!(firing));
        }
    })
    .map_err(anyhow::Error::msg)
}

/// `Value` also converts from any text, so clap has to be told to parse it.
fn object(text: &str) -> Result<serde_json::Value, serde_json::Error> {
    serde_json::from_str::<serde_json::Map<_, _>>(text).map(serde_json::Value::Object)
}

fn action(text: &str) -> Result<Action, serde_json::Error> {
    serde_json::from_str(text)
}

/// Judge the action by the engagement, then ask the scanner.
fn scan(
    cfg: &Config,
    remote: &str,
    action: Action,
    plan: bool,
) -> Result<serde_json::Value, String> {
    let permit = Engagement::load(&cfg.engagement)?.permit(action, chrono::Utc::now())?;
    let mut hub = hub(cfg);
    if plan {
        return hub.plan(remote, &permit).map(|p| serde_json::json!(p));
    }
    hub.scan(remote, permit)
}

fn library(
    cfg: &Config,
    name: &str,
    questions: &[serde_json::Value],
) -> Result<Vec<serde_json::Value>, String> {
    let entry = cfg.libraries.iter().find(|l| l.name == name);
    let mut library = Library::open(entry.ok_or_else(|| format!("no library `{name}`"))?)?;
    let audit = Audit::new(&cfg.audit_log);
    let ask = |question| {
        let detail = serde_json::json!({ "library": name, "question": question });
        audit
            .write("library.call", "cli", detail)
            .map_err(|e| e.to_string())?;
        library.call(question)
    };
    questions.iter().map(ask).collect()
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

    match cli.command {
        Command::Discover => {
            let reg = Registry::discover(&cfg);
            println!("{}", serde_json::to_string_pretty(reg.all())?);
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
            let detail = serde_json::json!({ "id": id, "args": args });
            Audit::new(&cfg.audit_log).write("invoke", "cli", detail)?;
            let result = reg.invoke(&id, &args)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
            if !result.success() {
                std::process::exit(result.exit.unwrap_or(1));
            }
        }
        Command::Rhai { file, check } => {
            let script = std::fs::read_to_string(&file)?;
            if check {
                let fault = weapon_core::rhai_engine::check(&script);
                return fault.map_or(Ok(()), |f| Err(anyhow::Error::msg(f.message)));
            }
            let reg = Arc::new(Registry::discover(&cfg));
            let audit = weapon_core::audit::Audit::new(&cfg.audit_log);
            let out = weapon_core::rhai_engine::run_script(&cfg, reg, audit, &script, "cli")?;
            println!("{out}");
        }
        Command::Tools { remote } => {
            let tools = tokio::task::block_in_place(|| hub(&cfg).tools(&remote));
            println!(
                "{}",
                serde_json::to_string_pretty(&tools.map_err(anyhow::Error::msg)?)?
            );
        }
        Command::Call { remote, tool, json } => {
            let answer = tokio::task::block_in_place(|| hub(&cfg).call(&remote, &tool, &json));
            println!(
                "{}",
                serde_json::to_string_pretty(&answer.map_err(anyhow::Error::msg)?)?
            );
        }
        Command::Scan {
            remote,
            action,
            plan,
        } => {
            let job = tokio::task::block_in_place(|| scan(&cfg, &remote, action, plan));
            println!(
                "{}",
                serde_json::to_string_pretty(&job.map_err(anyhow::Error::msg)?)?
            );
        }
        Command::Library { name, questions } => {
            for answer in library(&cfg, &name, &questions).map_err(anyhow::Error::msg)? {
                println!("{answer}");
            }
        }
        Command::React {
            script,
            job,
            remote,
            live,
        } => {
            let script = std::fs::read_to_string(&script)?;
            tokio::task::block_in_place(|| react(&cfg, &script, &remote, &job, live))?;
        }
        Command::Serve => {
            let listener = tokio::net::TcpListener::bind(&cfg.bind).await?;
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
