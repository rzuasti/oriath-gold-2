//! The config file (`$XDG_CONFIG_HOME/oriath-gold/config.toml`) and the app's other files.

use std::path::{Path, PathBuf};

use og_core::prices::{Orb, Rates};
use serde::Deserialize;
use url::Url;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0} and HOME are not set")]
    NoHome(&'static str),
    #[error("no config file at {path}: create it with at least `league = \"<league>\"`")]
    Missing { path: PathBuf },
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Invalid {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("price_service must be an https URL: {0}")]
    PriceService(String),
    #[error("stash.trash_below must be an amount of div, ex or c, such as `1 c`: {0}")]
    TrashBelow(String),
}

/// Settings of the trade search (owner Q8: the rest is fixed to upstream defaults).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Trade league, as the trade site names it.
    pub league: String,
    /// Turn on the valuable stats of an item (Kalandra's value filters).
    #[serde(default = "yes")]
    pub smart_defaults: bool,
    /// Percent below an item's roll that a stat search starts from.
    #[serde(default = "default_stat_range")]
    pub stat_range: u32,
    /// One listing per seller.
    #[serde(default = "yes")]
    pub collapse_by_account: bool,
    /// The price service's folder of price files (https); no reference prices or estimate without it.
    #[serde(default)]
    pub price_service: Option<String>,
    /// Requests sent to the trade site at most in `budget_seconds`, below what its edge blocks; 0 for no budget.
    #[serde(default = "default_budget_requests")]
    pub budget_requests: u32,
    #[serde(default = "default_budget_seconds")]
    pub budget_seconds: u32,
    /// The game's window class (Proton's for PoE 2 by default).
    #[serde(default = "default_game_class")]
    pub game_class: String,
    /// The public stash tab to price in the background; off without it.
    #[serde(default)]
    pub stash: Option<StashConfig>,
}

/// The stash tab to price.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StashConfig {
    /// The account with its number: `Name#1234`.
    pub account: String,
    /// The tab's name.
    pub tab: String,
    /// A quad tab (24 cells a side).
    #[serde(default)]
    pub quad: bool,
    /// The tab is in a folder, whose row of tabs moves the grid down.
    #[serde(default)]
    pub folder: bool,
    /// Items worth less than this are trash: an amount of `div`, `ex` or `c`.
    #[serde(default = "default_trash_below")]
    pub trash_below: String,
}

fn default_trash_below() -> String {
    "1 c".to_owned()
}

/// An amount of one orb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Threshold {
    amount: f64,
    orb: Orb,
}

impl Threshold {
    /// Whether a price in divines is above this one, or equal but for the rounding of the price file's rates.
    pub fn is_met_by(self, divines: f64, rates: Rates) -> bool {
        let threshold = match self.orb {
            Orb::Divine => self.amount,
            Orb::Exalted => self.amount / rates.exalted,
            Orb::Chaos => self.amount / rates.chaos,
        };
        divines >= threshold * 0.99
    }
}

impl StashConfig {
    pub fn trash_below(&self) -> Result<Threshold, ConfigError> {
        let text = self.trash_below.trim();
        let split = text
            .find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(text.len());
        let (amount, orb) = text.split_at(split);
        let orb = match orb {
            "div" => Some(Orb::Divine),
            "ex" => Some(Orb::Exalted),
            "c" => Some(Orb::Chaos),
            _ => None,
        };
        let amount = amount.trim().parse::<f64>().ok();
        match (amount.filter(|a| a.is_finite() && *a >= 0.0), orb) {
            (Some(amount), Some(orb)) => Ok(Threshold { amount, orb }),
            _ => Err(ConfigError::TrashBelow(self.trash_below.clone())),
        }
    }
}

fn default_game_class() -> String {
    og_platform::hyprland::DEFAULT_GAME_CLASS.to_owned()
}

fn default_budget_requests() -> u32 {
    20
}

fn default_budget_seconds() -> u32 {
    180
}

fn yes() -> bool {
    true
}

fn default_stat_range() -> u32 {
    10
}

impl Config {
    pub fn load() -> Result<Self, ConfigError> {
        let path = dir("XDG_CONFIG_HOME", ".config")?.join("config.toml");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(ConfigError::Missing { path });
            }
            Err(source) => return Err(ConfigError::Read { path, source }),
        };
        Self::parse(&text).map_err(|source| ConfigError::Invalid { path, source })
    }

    fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// The price service's folder URL, ending in `/` so file names join onto it.
    pub fn price_service(&self) -> Result<Option<Url>, ConfigError> {
        let Some(text) = &self.price_service else {
            return Ok(None);
        };
        let folder = if text.ends_with('/') {
            text.clone()
        } else {
            format!("{text}/")
        };
        match Url::parse(&folder) {
            Ok(url)
                if url.scheme() == "https" && url.query().is_none() && url.fragment().is_none() =>
            {
                Ok(Some(url))
            }
            _ => Err(ConfigError::PriceService(text.clone())),
        }
    }
}

/// `$XDG_CACHE_HOME/oriath-gold`: files the app can download again.
pub fn cache_dir() -> Result<PathBuf, ConfigError> {
    dir("XDG_CACHE_HOME", ".cache")
}

/// `$XDG_STATE_HOME/oriath-gold`: state kept across restarts.
pub fn state_dir() -> Result<PathBuf, ConfigError> {
    dir("XDG_STATE_HOME", ".local/state")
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

/// Writes a file whole or not at all: readers never see half of it.
pub fn write_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, contents)?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_fill_the_rest() {
        let config = Config::parse(r#"league = "Fate of the Vaal""#).unwrap();
        assert_eq!(
            config,
            Config {
                league: "Fate of the Vaal".into(),
                smart_defaults: true,
                stat_range: 10,
                collapse_by_account: true,
                price_service: None,
                budget_requests: 20,
                budget_seconds: 180,
                game_class: "steam_app_2694490".into(),
                stash: None,
            }
        );
    }

    #[test]
    fn the_price_service_is_an_https_folder() {
        let url = |text: &str| {
            Config::parse(&format!(
                "league = \"Standard\"\nprice_service = \"{text}\""
            ))
            .unwrap()
            .price_service()
        };
        assert_eq!(
            url("https://prices.example/prices")
                .unwrap()
                .unwrap()
                .as_str(),
            "https://prices.example/prices/"
        );
        assert!(url("http://prices.example/").is_err());
        assert!(url("https://prices.example/p?t=1").is_err());
        assert!(url("not a url").is_err());
    }

    #[test]
    fn the_stash_needs_an_account_and_a_tab() {
        let stash = |rest: &str| Config::parse(&format!("league = \"Standard\"\n[stash]\n{rest}"));
        let read = stash("account = \"Name#1234\"\ntab = \"loot\"\nquad = true")
            .unwrap()
            .stash
            .unwrap();
        assert_eq!(
            read,
            StashConfig {
                account: "Name#1234".into(),
                tab: "loot".into(),
                quad: true,
                folder: false,
                trash_below: "1 c".into(),
            }
        );
        assert!(stash("tab = \"loot\"").is_err());
        assert!(stash("account = \"Name#1234\"\ntab = \"loot\"\nsize = 1").is_err());
    }

    #[test]
    fn the_trash_threshold_is_an_amount_of_an_orb() {
        let rates = Rates {
            exalted: 400.0,
            chaos: 25.0,
        };
        let met = |text: &str, divines: f64| {
            StashConfig {
                account: String::new(),
                tab: String::new(),
                quad: false,
                folder: false,
                trash_below: text.into(),
            }
            .trash_below()
            .map(|t| t.is_met_by(divines, rates))
        };
        for (text, divines) in [("1 c", 0.04), ("2ex", 0.005), ("0.5 div", 0.5)] {
            assert!(met(text, divines).unwrap(), "{text}");
            assert!(!met(text, divines * 0.95).unwrap(), "{text}");
        }
        // The file's price of a Chaos Orb and its chaos rate are rounded apart.
        assert!(met("1 c", 0.03999).unwrap());
        for bad in ["", "5", "c", "-1 c", "1 orb", "nan c"] {
            assert!(met(bad, 1.0).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_keys_and_a_missing_league_are_errors() {
        assert!(Config::parse("league = \"Standard\"\nhotkey = \"x\"").is_err());
        assert!(Config::parse("smart_defaults = false").is_err());
    }
}
