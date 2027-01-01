//! `oriath-gold stash --json`: reads the configured stash tab once and prints its items.

use std::rc::Rc;

use og_core::trade::client::TradeError;

use crate::config::Config;
use crate::dirs::Dirs;
use crate::pricer::{CheckError, Pricer};
use crate::stash::Stash;

impl From<CheckError> for StashError {
    fn from(error: CheckError) -> Self {
        match error {
            CheckError::Trade(TradeError::SignInNeeded) => Self::SignIn,
            error => Self::Check(error),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StashError {
    #[error("no [stash] in the config")]
    NotConfigured,
    #[error(transparent)]
    Config(#[from] crate::config::ConfigError),
    #[error("sign in first: oriath-gold login")]
    SignIn,
    #[error(transparent)]
    Check(CheckError),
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
    let config = Config::load()?;
    let settings = config.stash.clone().ok_or(StashError::NotConfigured)?;
    let dirs = Dirs::from_xdg()?;
    let pricer = Pricer::from_config(&config, &dirs).await?;
    let stash = Stash::new(Rc::new(pricer), settings, dirs.state);
    stash.read(&|_| {}).await?;
    println!("{:#}", stash.to_json());
    Ok(())
}
