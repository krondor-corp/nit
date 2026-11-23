//! The `nit-server` binary. With no arguments (or `serve`) it reads the
//! config, opens the database and serves until told to stop. The other
//! commands are the operator's: workspaces, and the keys that act in
//! them ([`nit_server::admin`]).

use std::fmt::Display;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use chrono::{DateTime, SecondsFormat, Utc};
use clap::{Args, Parser, Subcommand};

use nit_core::agents::agents_path;
use nit_core::{Agents, AgentsError};
use nit_server::admin::{self, AdminError, KeyEntry};
use nit_server::config::Config;
use nit_server::db::Database;
use nit_server::mux::{self, MuxError};
use nit_server::runtime::{Service, ShutdownHandle};
use nit_server::server::HttpServer;
use nit_server::state::AppState;
use nit_server::workers::Worker;
use nit_server::workspaces::Workspace;

#[derive(Parser)]
#[command(
    name = "nit-server",
    about = "The nit server, and the commands its operator runs beside it",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the server (the default)
    Serve,
    /// The workspaces on this server
    #[command(subcommand)]
    Workspace(WorkspaceCommand),
    /// The API keys that may call this server
    #[command(subcommand)]
    Key(KeyCommand),
}

#[derive(Subcommand)]
enum WorkspaceCommand {
    /// Make a workspace
    Create(WorkspaceCreate),
    /// List the workspaces
    Ls,
}

#[derive(Args)]
struct WorkspaceCreate {
    /// Its short name: lowercase letters, digits and dashes
    slug: String,
    /// What to call it (defaults to the slug)
    #[arg(long)]
    name: Option<String>,
}

#[derive(Subcommand)]
enum KeyCommand {
    /// Mint a key. The token is printed once and can't be read back
    Create(KeyCreate),
    /// List keys, revoked ones included
    Ls(KeyLs),
    /// Stop a key working
    Revoke(KeyRevoke),
}

#[derive(Args)]
struct KeyCreate {
    /// The workspace the key acts in
    workspace: String,
    /// What the key is for: a machine, an agent
    #[arg(long, default_value = "default")]
    name: String,
}

#[derive(Args)]
struct KeyLs {
    /// Only this workspace's keys
    workspace: Option<String>,
}

#[derive(Args)]
struct KeyRevoke {
    /// The start of the key's token, as `key ls` shows it
    prefix: String,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(e) => return fail(e),
    };
    let serving = matches!(cli.command, None | Some(Command::Serve));
    if serving {
        tracing_subscriber::fmt()
            .with_max_level(config.log_level)
            .init();
    }
    let db = match Database::open(&config.database_path()).await {
        Ok(db) => db,
        Err(e) => return fail(e),
    };

    let done = match cli.command {
        None | Some(Command::Serve) => return serve(&config, db).await,
        Some(Command::Workspace(command)) => workspace(command, &db).await,
        Some(Command::Key(command)) => key(command, &db).await,
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(e),
    }
}

fn fail(e: impl Display) -> ExitCode {
    eprintln!("nit-server: {e}");
    ExitCode::FAILURE
}

#[derive(Debug, thiserror::Error)]
enum ServeError {
    #[error(transparent)]
    Mux(#[from] MuxError),
    #[error("{}: {source}", .path.display())]
    DataDir {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Agents(#[from] AgentsError),
}

async fn serve(config: &Config, db: Database) -> ExitCode {
    match start(config, db).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(e),
    }
}

async fn start(config: &Config, db: Database) -> Result<(), ServeError> {
    let mux = mux::from_config(&config.mux, config.mux_server.clone())?;
    // Opening the database made the directory.
    let data_dir = fs::canonicalize(&config.data_dir).map_err(|source| ServeError::DataDir {
        path: config.data_dir.clone(),
        source,
    })?;
    let interrupted = Worker::fail_interrupted(&db).await?;
    if interrupted > 0 {
        tracing::warn!("{interrupted} worker(s) were mid-setup when the server last stopped");
    }
    let agents_file = agents_path()?;
    // Read again at each spawn; said now so a mistake isn't found then.
    match Agents::load_from(&agents_file) {
        Ok(agents) => {
            let names: Vec<_> = agents.agents().map(|(name, _)| name).collect();
            tracing::info!(
                "agents: {} (default {}), from {}",
                names.join(", "),
                agents.default_name(),
                agents_file.display()
            );
        }
        Err(e) => tracing::warn!("no worker can use a configured agent until this is fixed: {e}"),
    }
    let state = AppState::new(config.listen_address, db, data_dir, mux, agents_file);
    let (mut handle, shutdown_rx) = ShutdownHandle::new();
    handle.push(HttpServer::spawn(state, shutdown_rx));
    handle.wait().await;
    Ok(())
}

async fn workspace(command: WorkspaceCommand, db: &Database) -> Result<(), AdminError> {
    match command {
        WorkspaceCommand::Create(args) => {
            let made = Workspace::create(&args.slug, args.name.as_deref(), db).await?;
            eprintln!("created the workspace {}", made.slug());
            eprintln!("next: nit-server key create {}", made.slug());
        }
        WorkspaceCommand::Ls => {
            for w in Workspace::list(db).await? {
                println!("{:<24} {}", w.slug(), w.name());
            }
        }
    }
    Ok(())
}

async fn key(command: KeyCommand, db: &Database) -> Result<(), AdminError> {
    match command {
        KeyCommand::Create(args) => {
            let (entry, token) = admin::create_key(db, &args.workspace, &args.name).await?;
            // The token alone on stdout, so it can be piped or captured.
            println!("{token}");
            eprintln!(
                "a key \"{}\" for the workspace {}. This is the only time it is shown.",
                entry.key.name(),
                entry.workspace.slug()
            );
            eprintln!("on the machine that will use it: nit login --server <this server's url>");
        }
        KeyCommand::Ls(args) => {
            for entry in admin::keys(db, args.workspace.as_deref()).await? {
                println!("{}", key_line(&entry));
            }
        }
        KeyCommand::Revoke(args) => {
            let revoked = admin::revoke_key(db, &args.prefix).await?;
            eprintln!("revoked \"{}\" ({})", revoked.name(), revoked.prefix());
        }
    }
    Ok(())
}

fn key_line(entry: &KeyEntry) -> String {
    let key = &entry.key;
    let state = match (key.revoked_at(), key.last_used_at()) {
        (Some(at), _) => format!("revoked {}", date(at)),
        (None, Some(at)) => format!("last used {}", date(at)),
        (None, None) => "never used".to_string(),
    };
    format!(
        "{:<12} {:<20} {:<20} {}",
        key.prefix(),
        entry.workspace.slug(),
        key.name(),
        state
    )
}

fn date(at: &DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}
