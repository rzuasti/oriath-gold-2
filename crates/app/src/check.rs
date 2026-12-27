//! `oriath-gold check --json`: a headless price check against the live trade site, run by hand.
//!
//! The active preset's filters are searched as built: what the panel would search before any edit.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use og_core::data::{DataError, GameData, TradeData};
use og_core::estimate;
use og_core::filters::{self, FilterOptions, StatFilter, Target};
use og_core::item::Item;
use og_core::parser::{self, ParseError};
use og_core::prices::{self, PriceFile};
use og_core::trade::client::{Client, DataList, TradeError};
use og_core::trade::limiter::{Limiter, LimiterState};
use og_core::trade::query::{self, QueryError, QueryRefs, TradeOptions};
use og_core::trade::transport::{HttpTransport, Transport};
use serde_json::{Value, json};

use crate::config::{self, Config, ConfigError};
use crate::prices::Loaded;
use crate::record::Recorder;

/// The trade lists are downloaded again when older than this (owner answer 16).
const TRADE_DATA_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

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
    Query(#[from] QueryError),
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
    let prices = runtime.block_on(load_prices(&config))?;
    let output = runtime.block_on(async {
        match record {
            Some(dir) => {
                check(
                    Recorder::new(transport, dir),
                    &config,
                    &text,
                    prices.as_ref(),
                )
                .await
            }
            None => check(transport, &config, &text, prices.as_ref()).await,
        }
    })?;
    println!(
        "{}",
        serde_json::to_string_pretty(&output).expect("JSON values serialize")
    );
    Ok(())
}

/// The league's price file, when the config names a price service; private leagues have none.
async fn load_prices(config: &Config) -> Result<Option<Loaded>, CheckError> {
    let Some(service) = config.price_service()? else {
        return Ok(None);
    };
    if is_private(&config.league) {
        return Ok(None);
    }
    let transport = HttpTransport::new().map_err(TradeError::from)?;
    let dir = config::cache_dir()?.join("prices");
    Ok(crate::prices::load(
        &transport,
        &service,
        &config.league,
        &dir,
        SystemTime::now(),
    )
    .await)
}

async fn check<T: Transport>(
    transport: T,
    config: &Config,
    text: &str,
    prices: Option<&Loaded>,
) -> Result<Value, CheckError> {
    let state_path = config::state_dir()?.join("rate-limits.json");
    let client = Client::new(transport, load_limiter(&state_path));
    let result = check_with(&client, config, text, prices).await;
    save_limiter(&state_path, client.limiter());
    result
}

async fn check_with<T: Transport>(
    client: &Client<T>,
    config: &Config,
    text: &str,
    prices: Option<&Loaded>,
) -> Result<Value, CheckError> {
    let trade_data = trade_data(client).await?;
    let data = GameData::embedded()?;
    let item = parser::parse(text, &data, trade_data.as_ref())?;
    // After parsing: text that is no item costs no request.
    let league = &config.league;
    let listed = client.leagues().await?;
    if !listed.iter().any(|l| l.id == *league) && !is_private(league) {
        return Err(TradeError::LeagueNotListed(league.clone()).into());
    }
    let summary = json!({
        "name": item.base.name,
        "ref_name": item.base.ref_name,
        "category": item.category,
        "rarity": item.rarity,
    });
    let now = SystemTime::now();
    let reference = prices.map(|loaded| reference(&loaded.file, &item));
    let price_file = prices.map(|loaded| json!({ "age_seconds": loaded.age(now).as_secs() }));

    let options = FilterOptions {
        stat_range: config.stat_range,
        smart_defaults: config.smart_defaults,
    };
    let presets = filters::presets(&item, &data, &options);
    let preset = presets.active();
    let stats: Vec<_> = preset.stats.iter().map(stat_summary).collect();
    let searched = json!({ "preset": preset.kind, "item": preset.item, "stats": stats });

    if query::uses_exchange(&item, &preset.stats)
        && let Some(request) = query::build_exchange(&item, &preset.item)
    {
        let outcome = og_core::trade::check::exchange(client, league, &request).await?;
        return Ok(json!({
            "league": league,
            "item": summary,
            "prices": price_file,
            "reference": reference,
            "filters": searched,
            "exchange": request,
            "outcome": outcome,
        }));
    }

    let refs = QueryRefs::new(&data)?;
    let trade = TradeOptions {
        collapse: config.collapse_by_account,
    };
    let request = query::build_search(&preset.item, &preset.stats, &trade, &refs)?;
    let outcome = og_core::trade::check::search(client, league, &request).await?;
    // Kalandra estimates no stackable: its listings ask per stack.
    let estimate = prices
        .filter(|_| item.stack_size.is_none())
        .and_then(|loaded| {
            let asks = estimate::asks(
                &outcome.listings,
                |tag| loaded.file.divines_per(&data, tag),
                now,
            );
            estimate::estimate(&asks, outcome.total)
        });
    Ok(json!({
        "league": league,
        "item": summary,
        "prices": price_file,
        "reference": reference,
        "filters": searched,
        "search": request,
        "outcome": {
            "query_id": outcome.query_id,
            "total": outcome.total,
            "inexact": outcome.inexact,
            "partial": outcome.partial,
            "estimate": estimate,
            "rows": outcome.rows,
        },
    }))
}

/// The item's price in the price file: `null` when it has no entry.
fn reference(file: &PriceFile, item: &Item) -> Value {
    let Some(key) = prices::price_key(item) else {
        return Value::Null;
    };
    match file.get(&key) {
        Some(entry) => json!({
            "divines": entry.divines,
            "key": key,
            "category": entry.category.kind,
            "details_id": entry.details_id,
        }),
        None => Value::Null,
    }
}

/// A stat filter in one line: what it is, whether it is on, and its range.
fn stat_summary(filter: &StatFilter) -> serde_json::Value {
    let target = match &filter.search.target {
        Target::Stat(ids) => json!(ids),
        Target::Internal(id) => json!(id),
    };
    json!({
        "on": filter.search.enabled,
        "text": filter.view.text,
        "tag": filter.view.tag,
        "target": target,
        "min": filter.search.min,
        "max": filter.search.max,
        "hidden": filter.view.hidden,
    })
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
