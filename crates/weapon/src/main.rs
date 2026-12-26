//! weapon: weaponize a local dev workspace and re-expose it over MCP and HTTP.

mod app;
mod http;
mod mcp;
mod openapi;

use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use weapon_core::{Config, Registry};

#[derive(Parser, Debug)]
#[command(
    name = "weapon",
    version,
    about = "Weaponize a dev workspace over MCP and Swagger"
)]
struct Cli {
    /// Path to a TOML config file.
    #[arg(long, global = true, env = "WEAPON_CONFIG")]
    config: Option<PathBuf>,

    /// Override the workspace root to weaponize.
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
    Rhai { file: PathBuf },
    /// Serve the HTTP OpenAPI/Swagger surface.
    Serve,
    /// Serve the MCP stdio surface.
    Mcp,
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
            let result = reg.invoke(&id, &args)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
            if !result.success() {
                std::process::exit(result.exit.unwrap_or(1));
            }
        }
        Command::Rhai { file } => {
            let reg = Arc::new(Registry::discover(&cfg));
            let audit = weapon_core::audit::Audit::new(&cfg.audit_log);
            let script = std::fs::read_to_string(&file)?;
            let out = weapon_core::rhai_engine::run_script(&cfg, reg, audit, &script, "cli")?;
            println!("{out}");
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
