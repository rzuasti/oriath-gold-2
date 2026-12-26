//! `oriath-gold`: the overlay daemon, plus the commands that talk to it and the headless test commands.

use std::io::IsTerminal as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod daemon;
mod placement;
mod socket;

use socket::Request;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the overlay and wait for commands.
    Daemon,
    /// Price-check the item under the cursor (sent to the running daemon).
    Check,
    /// Hide the overlay (sent to the running daemon).
    Hide,
    /// Parse copied item text and print the item as JSON. Reads stdin when no file is given.
    Parse { file: Option<PathBuf> },
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();

    let result: Result<(), Box<dyn std::error::Error>> = match Cli::parse().command {
        Command::Daemon => daemon::run().map_err(Into::into),
        Command::Check => send(Request::Check),
        Command::Hide => send(Request::Hide),
        Command::Parse { .. } => {
            eprintln!("oriath-gold parse: not implemented yet (see docs/plan.md)");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("oriath-gold: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Sends one request to the running daemon.
fn send(request: Request) -> Result<(), Box<dyn std::error::Error>> {
    let path = socket::default_path()?;
    socket::send(&path, request)?;
    Ok(())
}
