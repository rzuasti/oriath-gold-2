//! Where the app keeps its files, by the XDG folders.

use std::path::PathBuf;

use crate::config::ConfigError;

/// The folders the app writes to.
#[derive(Debug, Clone)]
pub struct Dirs {
    /// `$XDG_STATE_HOME/oriath-gold`: state kept across restarts (rate limits, logs, stash prices).
    pub state: PathBuf,
    /// `$XDG_CACHE_HOME/oriath-gold`: files the app can download again (trade lists, price files).
    pub cache: PathBuf,
}

impl Dirs {
    pub fn from_xdg() -> Result<Self, ConfigError> {
        Ok(Self {
            state: dir("XDG_STATE_HOME", ".local/state")?,
            cache: dir("XDG_CACHE_HOME", ".cache")?,
        })
    }

    /// The price files, one per league.
    pub fn prices(&self) -> PathBuf {
        self.cache.join("prices")
    }
}

/// `$XDG_CONFIG_HOME/oriath-gold`.
pub fn config_dir() -> Result<PathBuf, ConfigError> {
    dir("XDG_CONFIG_HOME", ".config")
}

/// `$<var>/oriath-gold`, or `$HOME/<fallback>/oriath-gold`.
fn dir(var: &'static str, fallback: &str) -> Result<PathBuf, ConfigError> {
    let base = match std::env::var_os(var).filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => {
            PathBuf::from(std::env::var_os("HOME").ok_or(ConfigError::NoHome(var))?).join(fallback)
        }
    };
    Ok(base.join("oriath-gold"))
}
