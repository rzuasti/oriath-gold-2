//! `oriath-gold stash --json`: reads the configured stash tab once and prints its items.

use std::rc::Rc;

use og_core::trade::client::TradeError;
use og_core::trade::transport::HttpTransport;

use crate::config::{self, Config};
use crate::pricer::{CheckError, Dirs, Pricer, load_prices};
use crate::stash::Stash;

#[derive(Debug, thiserror::Error)]
pub enum StashError {
    #[error("no [stash] in the config")]
    NotConfigured,
    #[error(transparent)]
    Check(#[from] CheckError),
    #[error("no runtime: {0}")]
    Runtime(#[from] std::io::Error),
}

pub fn run() -> Result<(), StashError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(read())
}

async fn read() -> Result<(), StashError> {
    let config = Config::load().map_err(CheckError::from)?;
    let settings = config.stash.clone().ok_or(StashError::NotConfigured)?;
    let transport = HttpTransport::new()
        .map_err(TradeError::from)
        .map_err(CheckError::from)?;
    let prices = load_prices(&config).await?;
    let dirs = Dirs::from_xdg().map_err(CheckError::from)?;
    let pricer = Pricer::new(transport, &config, prices, &dirs).await?;
    let state = config::state_dir().map_err(CheckError::from)?;
    let stash = Stash::new(Rc::new(pricer), settings, state).map_err(CheckError::from)?;
    stash.read(&|_| {}).await?;
    println!("{:#}", stash.to_json());
    Ok(())
}
