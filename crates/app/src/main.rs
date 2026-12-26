//! `oriath-gold`: the overlay daemon, plus the commands that talk to it and the headless test commands.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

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

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Self::Daemon => "daemon",
            Self::Check => "check",
            Self::Hide => "hide",
            Self::Parse { .. } => "parse",
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    eprintln!(
        "oriath-gold {}: not implemented yet (see docs/plan.md)",
        cli.command.name()
    );
    ExitCode::from(2)
}
