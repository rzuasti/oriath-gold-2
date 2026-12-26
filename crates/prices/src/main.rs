//! Builds one price file per league from poe.ninja's PoE 2 economy API.
//!
//! Runs once and exits; a systemd timer runs it hourly and a web server serves the output folder.

use std::process::ExitCode;

fn main() -> ExitCode {
    eprintln!("og-prices: not implemented yet (see docs/plan.md, milestone 3)");
    ExitCode::from(2)
}
