use anyhow::Result;
use clap::{Parser, Subcommand};
use clap_complete::Shell;

mod commands;
mod config;
mod daemon;
mod daemon_client;
mod mcp;

#[derive(Parser)]
#[command(name = "mcp-cli", version, about = "Wrap any MCP server as shell commands")]
struct Cli {
    #[arg(short, long, global = true, help = "Path to config (default: ~/.config/mcp-cli/config.json)")]
    config: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List backends and their tools
    List {
        #[arg(long, help = "Emit JSON instead of text")]
        json: bool,
    },
    /// Call a tool on a backend
    Call {
        backend: String,
        tool: String,
        #[arg(long, default_value = "{}", help = "Tool arguments as JSON")]
        args: String,
    },
    /// Show a tool's input schema
    Schema {
        backend: String,
        tool: String,
    },
    /// Show which backend daemons are running
    Status,
    /// Stop a backend daemon (or all of them)
    Stop {
        backend: Option<String>,
        #[arg(long, help = "Stop every backend daemon")]
        all: bool,
    },
    /// Print shell completion script for the given shell
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
    /// Bootstrap mcp-cli config from an existing MCP client config
    Init {
        /// Source config file to read `mcpServers` from
        #[arg(long)]
        from: String,
        /// Backend names to leave in the source (e.g., `--keep name1,name2`)
        #[arg(long, value_delimiter = ',')]
        keep: Vec<String>,
        /// Overwrite existing backends in the destination
        #[arg(long)]
        force: bool,
        /// Print the plan without writing any files
        #[arg(long)]
        dry_run: bool,
    },
    /// Internal: run as a long-lived daemon for a backend (invoked automatically)
    #[command(hide = true)]
    Daemon { backend: String },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Completions { shell } => return commands::completions::run::<Cli>(shell),
        Command::Init { ref from, ref keep, force, dry_run } => {
            return commands::init::run(from, keep, cli.config.as_deref(), force, dry_run);
        }
        _ => {}
    }

    let config_path = config::resolve_path(cli.config.as_deref())?;
    let cfg = config::load(&config_path)?;
    let cfg_override = cli.config.as_deref();

    match cli.command {
        Command::List { json } => commands::list::run(&cfg, cfg_override, json).await,
        Command::Call { backend, tool, args } => {
            commands::call::run(&cfg, cfg_override, &backend, &tool, &args).await
        }
        Command::Schema { backend, tool } => {
            commands::schema::run(&cfg, cfg_override, &backend, &tool).await
        }
        Command::Status => commands::status::run(&cfg).await,
        Command::Stop { backend, all } => commands::stop::run(&cfg, backend.as_deref(), all).await,
        Command::Daemon { backend } => commands::daemon::run(&cfg, &backend).await,
        Command::Completions { .. } | Command::Init { .. } => unreachable!("handled above"),
    }
}
