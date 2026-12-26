//! `oriath-gold check --json`: a headless price check against the live trade site, run by hand.
//!
//! For now it searches by name and base (or the exchange for stackables) without filters; the filters land per item
//! kind (M2).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use og_core::data::{DataError, GameData, TradeData};
use og_core::item::{Item, Rarity};
use og_core::parser::{self, ParseError};
use og_core::trade::api::{
    ExchangeRequest, GroupType, OptionValue, Query, SearchRequest, Sort, StatGroup,
};
use og_core::trade::client::{Client, DataList, FETCH_PAGE, SEARCH_WAIT_LIMIT, TradeError};
use og_core::trade::limiter::{Limiter, LimiterState};
use og_core::trade::transport::{HttpTransport, Transport};
use serde_json::{Value, json};

use crate::config::{self, Config, ConfigError};
use crate::record::Recorder;

/// The trade lists are downloaded again when older than this (owner answer 16).
const TRADE_DATA_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// Pages fetched by this first version of the check.
const PAGES: usize = 2;
/// Currencies a buyer pays with on the exchange, most valuable first.
const PAY_WITH: [&str; 3] = ["divine", "exalted", "chaos"];

#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("cannot read the item text: {0}")]
    Read(#[from] std::io::Error),
    #[error("game data: {0}")]
    Data(#[from] DataError),
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error(transparent)]
    Trade(#[from] TradeError),
}

pub fn run(file: Option<&Path>, record: Option<PathBuf>) -> Result<(), CheckError> {
    let config = Config::load()?;
    let text = crate::parse::read_input(file)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let transport = HttpTransport::new().map_err(TradeError::from)?;
    let output = runtime.block_on(async {
        match record {
            Some(dir) => check(Recorder::new(transport, dir), &config, &text).await,
            None => check(transport, &config, &text).await,
        }
    })?;
    println!(
        "{}",
        serde_json::to_string_pretty(&output).expect("JSON values serialize")
    );
    Ok(())
}

async fn check<T: Transport>(
    transport: T,
    config: &Config,
    text: &str,
) -> Result<Value, CheckError> {
    let state_path = config::state_dir()?.join("rate-limits.json");
    let client = Client::new(transport, load_limiter(&state_path));
    let result = check_with(&client, config, text).await;
    save_limiter(&state_path, client.limiter());
    result
}

async fn check_with<T: Transport>(
    client: &Client<T>,
    config: &Config,
    text: &str,
) -> Result<Value, CheckError> {
    let trade_data = trade_data(client).await?;
    let league = &config.league;
    let listed = client.leagues().await?;
    if !listed.iter().any(|l| l.id == *league) && !is_private(league) {
        return Err(TradeError::LeagueNotListed(league.clone()).into());
    }

    let data = GameData::embedded()?;
    let item = parser::parse(text, &data, trade_data.as_ref())?;
    let summary = json!({
        "name": item.base.name,
        "ref_name": item.base.ref_name,
        "category": item.category,
        "rarity": item.rarity,
    });

    if let Some(tag) = &item.base.trade_tag {
        let have = PAY_WITH
            .iter()
            .filter(|c| **c != tag.as_str())
            .map(|c| (*c).to_owned())
            .collect();
        let request = ExchangeRequest::new(have, vec![tag.clone()], None);
        let outcome = client.exchange(league, &request).await?;
        return Ok(
            json!({ "league": league, "item": summary, "exchange": request, "outcome": outcome }),
        );
    }

    let request = search_by_name(&item);
    let search = client.search(league, &request).await?;
    let mut listings = Vec::new();
    let mut partial = false;
    for page in search.result.chunks(FETCH_PAGE).take(PAGES) {
        match client
            .fetch(&search.id, page, Some(SEARCH_WAIT_LIMIT))
            .await
        {
            Ok(found) => listings.extend(found),
            // A page that would wait too long ends the check with what it has.
            Err(TradeError::RateLimited { .. }) => {
                partial = true;
                break;
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(json!({
        "league": league,
        "item": summary,
        "search": request,
        "outcome": {
            "query_id": search.id,
            "total": search.total,
            "inexact": search.inexact,
            "partial": partial,
            "listings": listings,
        },
    }))
}

/// A search by the item's name (uniques) and base, with no filters yet.
fn search_by_name(item: &Item) -> SearchRequest {
    let unique = item.rarity == Some(Rarity::Unique);
    let base = match &item.base.unique {
        Some(unique) => unique.base.clone(),
        None => item.base.ref_name.clone(),
    };
    SearchRequest {
        query: Query {
            status: OptionValue::new("securable"),
            name: unique.then(|| item.base.ref_name.clone()),
            item_type: Some(base),
            stats: vec![StatGroup {
                group_type: GroupType::And,
                filters: Vec::new(),
            }],
        },
        sort: Sort::default(),
    }
}

/// Private leagues are not in the public list: `Name (PL123)`.
fn is_private(league: &str) -> bool {
    league.rsplit_once("(PL").is_some_and(|(_, rest)| {
        rest.strip_suffix(')')
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn load_limiter(path: &Path) -> Limiter {
    let limiter = Limiter::new();
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<LimiterState>(&bytes) {
            Ok(state) => limiter.restore(state),
            Err(error) => {
                tracing::warn!(%error, "saved rate limits unreadable; starting without them")
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!(%error, "cannot read the saved rate limits"),
    }
    limiter
}

fn save_limiter(path: &Path, limiter: &Limiter) {
    let state = serde_json::to_vec(&limiter.state()).expect("limiter state serializes");
    if let Err(error) = config::write_atomic(path, &state) {
        tracing::warn!(%error, "cannot save the rate limits");
    }
}

/// The trade site's item and stat lists: from the cache, downloaded when older than a day. A failed download or a
/// shorter list keeps the cached one; without any, the parser runs without the fallback.
async fn trade_data<T: Transport>(client: &Client<T>) -> Result<Option<TradeData>, CheckError> {
    let dir = config::cache_dir()?;
    let items_path = dir.join("trade-items.json");
    let stats_path = dir.join("trade-stats.json");
    let cached = |path: &Path| std::fs::read_to_string(path).ok();
    let fresh = [&items_path, &stats_path].iter().all(|path| {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .is_ok_and(|modified| {
                SystemTime::now()
                    .duration_since(modified)
                    .is_ok_and(|age| age < TRADE_DATA_MAX_AGE)
            })
    });
    let (mut items, mut stats) = (cached(&items_path), cached(&stats_path));
    if !fresh {
        for (list, path, current) in [
            (DataList::Items, &items_path, &mut items),
            (DataList::Stats, &stats_path, &mut stats),
        ] {
            match client.data_list(list).await {
                Ok(body) if entries(&body) >= current.as_deref().map_or(0, entries) => {
                    if let Err(error) = config::write_atomic(path, body.as_bytes()) {
                        tracing::warn!(%error, "cannot cache the trade list");
                    }
                    *current = Some(body);
                }
                Ok(_) => tracing::warn!(?list, "trade list shrank; keeping the cached one"),
                Err(error) if current.is_some() => {
                    tracing::warn!(?list, %error, "trade list download failed; keeping the cached one");
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
    let (Some(items), Some(stats)) = (items, stats) else {
        return Ok(None);
    };
    match TradeData::from_api(&items, &stats) {
        Ok(data) => Ok(Some(data)),
        Err(error) => {
            tracing::warn!(%error, "cached trade lists unreadable; parsing without them");
            Ok(None)
        }
    }
}

/// Entries in a trade list body (`result[].entries[]`); 0 if it does not read.
fn entries(body: &str) -> usize {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            Some(
                v.get("result")?
                    .as_array()?
                    .iter()
                    .filter_map(|group| group.get("entries")?.as_array().map(Vec::len))
                    .sum(),
            )
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_leagues_are_recognised() {
        assert!(is_private("My League (PL12345)"));
        assert!(!is_private("Fate of the Vaal"));
        assert!(!is_private("Odd (PLx)"));
    }

    #[test]
    fn trade_lists_are_counted_by_entry() {
        let body = r#"{"result":[{"id":"a","entries":[{},{}]},{"id":"b","entries":[{}]}]}"#;
        assert_eq!(entries(body), 3);
        assert_eq!(entries("<html>"), 0);
    }
}
