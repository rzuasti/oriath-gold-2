//! `oriath-gold`: the overlay daemon, plus the commands that talk to it and the headless test commands.

use std::io::IsTerminal as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod check;
mod config;
mod daemon;
mod dirs;
mod history;
mod parse;
mod placement;
mod pricer;
mod prices;
mod recent;
mod record;
mod session;
mod socket;
mod stash;
mod stash_command;
#[cfg(test)]
mod test_support;
mod worker;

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
    /// Price-check the item under the cursor (sent to the running daemon). With `--json`, price-check item text
    /// against the trade site and print the result instead (reads stdin when no file is given).
    Check {
        #[arg(long)]
        json: bool,
        #[arg(requires = "json")]
        file: Option<PathBuf>,
        /// Save each trade request and response, scrubbed, as test fixtures in this folder.
        #[arg(long, requires = "json")]
        record: Option<PathBuf>,
    },
    /// Hide the overlay (sent to the running daemon).
    Hide,
    /// Show or hide the prices over the open stash tab (sent to the running daemon). With `--json`, read the tab from
    /// the trade site once, without searching its items, and print it instead.
    Stash {
        #[arg(long)]
        json: bool,
    },
    /// Sign in to the trade site in a window of its own, for the stash prices.
    Login,
    /// Forget the trade site session on this machine.
    Logout,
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
        Command::Check {
            json: true,
            file,
            record,
        } => check::run(file.as_deref(), record).map_err(Into::into),
        Command::Check { .. } => send(Request::Check),
        Command::Hide => send(Request::Hide),
        Command::Stash { json: true } => stash_command::run().map_err(Into::into),
        Command::Stash { json: false } => send(Request::Stash),
        Command::Login => session().and_then(|file| Ok(file.sign_in()?)),
        Command::Logout => session().and_then(|file| Ok(file.forget()?)),
        Command::Parse { file } => parse::run(file.as_deref()).map_err(Into::into),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("oriath-gold: {error}");
            ExitCode::FAILURE
        }
    }
}

fn session() -> Result<session::SessionFile, Box<dyn std::error::Error>> {
    Ok(session::SessionFile::new(&dirs::Dirs::from_xdg()?.state))
}

/// Sends one request to the running daemon.
fn send(request: Request) -> Result<(), Box<dyn std::error::Error>> {
    let path = socket::default_path()?;
    socket::send(&path, request)?;
    Ok(())
}
