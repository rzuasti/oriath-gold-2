// Ported from Kalandra priceService/price_service/__main__.py @ 32381f70 (AGPL-3.0).
//! Builds one league's price file from poe.ninja's PoE 2 economy API.
//!
//! Runs once and exits; a systemd timer runs it hourly and a web server serves the output folder.

mod cycle;
mod files;
mod ninja;
mod transform;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::SystemTime;

use clap::Parser;
use og_core::prices::CATEGORIES;
use og_core::trade::transport::{HttpTransport, Transport};
use tracing_subscriber::EnvFilter;

use crate::ninja::{NinjaClient, Pause, Sleep};

const USER_AGENT: &str = concat!(
    "og-prices/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/rzuasti/oriath-gold-2)"
);

/// Writes `<league>.json` and `index.json` into the output folder.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// poe.ninja's league id, such as "Runes of Aldur".
    #[arg(long)]
    league: String,
    /// The folder the web server serves; created if missing.
    #[arg(long)]
    output: PathBuf,
}

fn main() -> ExitCode {
    let args = Args::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();
    let transport = match HttpTransport::with(USER_AGENT, ninja::TIMEOUT) {
        Ok(transport) => transport,
        Err(error) => {
            tracing::error!(%error, "cannot set up HTTP");
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::error!(%error, "cannot start the runtime");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(run(&args, transport, Sleep, SystemTime::now()))
}

/// One run; success only when the league file and the index are written.
async fn run<T: Transport, P: Pause>(
    args: &Args,
    transport: T,
    pause: P,
    now: SystemTime,
) -> ExitCode {
    let mut client = NinjaClient::new(transport, pause);
    match cycle::run(&mut client, CATEGORIES, &args.league, &args.output, now).await {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra priceService/tests/test_main.py @ 32381f70 (AGPL-3.0).
    use std::fs;

    use super::*;
    use crate::ninja::fake::{FakeNinja, Recorded, fixture, ok, reply};

    fn args(output: &std::path::Path) -> Args {
        Args::try_parse_from([
            "og-prices",
            "--league",
            "Runes of Aldur",
            "--output",
            output.to_str().unwrap(),
        ])
        .unwrap()
    }

    fn routes() -> FakeNinja {
        FakeNinja::default()
            .route(
                "type=Currency",
                vec![ok(&fixture("exchange_currency.json"))],
            )
            .route(
                "type=UniqueWeapons",
                vec![ok(&fixture("stash_unique_weapons.json"))],
            )
            .route(
                "type=PrecursorTablets",
                vec![ok(&fixture("stash_precursor_tablets.json"))],
            )
            .route(
                "type=",
                vec![ok(r#"{"core": {"primary": "divine"}, "lines": []}"#)],
            )
    }

    #[tokio::test]
    async fn runs_once_over_every_category() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("missing/prices");
        let fake = routes();
        let mut pauses = Recorded::default();
        let code = run(&args(&output), fake.clone(), &mut pauses, SystemTime::now()).await;
        assert_eq!(code, ExitCode::SUCCESS);
        let mut names: Vec<_> = fs::read_dir(&output)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["index.json", "runesofaldur.json"]);
        assert_eq!(fake.urls().len(), CATEGORIES.len());
        assert_eq!(pauses.0, vec![ninja::PAUSE; CATEGORIES.len()]);
    }

    #[tokio::test]
    async fn a_stopped_run_fails_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let fake =
            FakeNinja::default().route("type=", vec![reply(429, &[("Retry-After", "60")], b"")]);
        let code = run(
            &args(dir.path()),
            fake.clone(),
            Recorded::default(),
            SystemTime::now(),
        )
        .await;
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(fake.urls().len(), 1);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn needs_a_league_and_an_output_folder() {
        assert!(Args::try_parse_from(["og-prices", "--output", "/srv/prices"]).is_err());
        assert!(Args::try_parse_from(["og-prices", "--league", "Standard"]).is_err());
    }

    #[test]
    fn identifies_itself() {
        assert!(USER_AGENT.starts_with("og-prices/"));
        assert!(USER_AGENT.ends_with(" (+https://github.com/rzuasti/oriath-gold-2)"));
    }
}
