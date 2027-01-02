//! One price check, as the panel and `check --json` run it: parse, presets, then the search or the exchange, with
//! the reference price and the estimate.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use og_core::data::{DataError, GameData, TradeData};
use og_core::estimate::{self, Estimate};
use og_core::files::write_atomic;
use og_core::filters::{self, FilterOptions, ItemFilters, Presets, StatFilter};
use og_core::item::{Item, ItemCategory, Rarity};
use og_core::parser::{self, ParseError};
use og_core::prices::{self, PriceKey};
use og_core::stash::search_what_sells;
use og_core::trade::api::{ExchangeRequest, SearchRequest, SearchResponse};
use og_core::trade::check::{ExchangeResult, SearchOutcome};
use og_core::trade::client::{Client, DataList, TradeError};
use og_core::trade::limiter::{Budget, Limiter, LimiterState, Share};
use og_core::trade::own::OwnListing;
use og_core::trade::query::{self, QueryError, QueryRefs, TradeOptions};
use og_core::trade::transport::{HttpTransport, Transport};
use serde::Serialize;
use serde_json::Value;

use crate::config::{Config, ConfigError};
use crate::dirs::Dirs;
use crate::prices::Loaded;
use crate::recent::Recent;
use crate::session::SessionFile;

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

/// What the panel shows of an item before any search.
#[derive(Debug, Clone, Serialize)]
pub struct ItemSummary {
    pub name: String,
    pub ref_name: String,
    pub category: Option<ItemCategory>,
    pub rarity: Option<Rarity>,
    /// How many the stack holds.
    pub stack: Option<u32>,
}

/// The item's price in the price file.
#[derive(Debug, Clone, Serialize)]
pub struct Reference {
    pub divines: f64,
    pub key: PriceKey,
    pub category: &'static str,
    pub details_id: Option<String>,
}

/// A parsed item: its summary, its presets and its reference price.
#[derive(Debug, Clone)]
pub struct Checked {
    pub item: ItemSummary,
    pub presets: Presets,
    pub reference: Option<Reference>,
    /// Whether to search without being asked: not with a price from the file, nor for rares and magic items, whose
    /// filters are worth a look first (decision 37).
    pub search_now: bool,
}

/// What a search found.
#[derive(Debug, Clone)]
pub enum Found {
    Search {
        request: Box<SearchRequest>,
        outcome: SearchOutcome,
        estimate: Option<Estimate>,
        /// In divines: what to ask for a sale within a day.
        quick_sale: Option<f64>,
    },
    Exchange {
        request: ExchangeRequest,
        outcome: ExchangeResult,
    },
}

/// The part of every request limit that background searches may fill (decision 41).
const BACKGROUND_PERCENT: u32 = 70;

/// How a search is run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// For the user, who waits for it.
    Now,
    /// The same search with its next page of listings.
    More,
    /// For nobody in particular: it leaves part of every limit to the user's own checks.
    Background,
}

/// Runs price checks: owns the game data, the trade client and its limits, and the price file.
pub struct Pricer<T> {
    client: Client<T>,
    /// The same client for searches nobody waits for.
    background: Client<T>,
    data: GameData,
    trade_data: Option<TradeData>,
    refs: QueryRefs,
    /// Swapped for a fresh one while searches share the pricer.
    prices: RefCell<Option<Loaded>>,
    league: String,
    /// Checked against the trade site's list once per pricer.
    league_listed: Cell<bool>,
    options: FilterOptions,
    trade: TradeOptions,
    limits_path: PathBuf,
    session: SessionFile,
    recent_searches: Recent<SearchOutcome>,
    recent_exchanges: Recent<ExchangeResult>,
}

impl Pricer<HttpTransport> {
    /// The pricer of the daemon and the commands: over HTTPS, with the league's price file.
    pub async fn from_config(config: &Config, dirs: &Dirs) -> Result<Self, CheckError> {
        let transport = HttpTransport::new().map_err(TradeError::from)?;
        let prices = load_prices(config, dirs).await?;
        Self::new(transport, config, prices, dirs).await
    }
}

impl<T: Transport> Pricer<T> {
    /// Loads the game data, the saved rate limits and the trade lists (downloaded when a day old).
    pub async fn new(
        transport: T,
        config: &Config,
        prices: Option<Loaded>,
        dirs: &Dirs,
    ) -> Result<Self, CheckError> {
        let limits_path = dirs.state.join("rate-limits.json");
        let budget = Budget {
            requests: config.budget_requests,
            window: Duration::from_secs(config.budget_seconds.into()),
        };
        let client = Client::new(transport, load_limiter(&limits_path).with_budget(budget));
        let trade_data = trade_data(&client, &dirs.cache).await?;
        let data = GameData::embedded()?;
        let refs = QueryRefs::new(&data)?;
        Ok(Self {
            background: client.within(Share::percent(BACKGROUND_PERCENT)),
            client,
            data,
            trade_data,
            refs,
            prices: RefCell::new(prices),
            league: config.league.clone(),
            league_listed: Cell::new(false),
            options: FilterOptions {
                stat_range: config.stat_range,
                smart_defaults: config.smart_defaults,
            },
            trade: TradeOptions {
                collapse: config.collapse_by_account,
            },
            limits_path,
            session: SessionFile::new(&dirs.state),
            recent_searches: Recent::new(),
            recent_exchanges: Recent::new(),
        })
    }

    pub fn league(&self) -> &str {
        &self.league
    }

    /// How old the price file is; `None` without one.
    pub fn price_age(&self, now: SystemTime) -> Option<Duration> {
        self.prices.borrow().as_ref().map(|loaded| loaded.age(now))
    }

    /// Whether the price file is missing or due for another download.
    pub fn prices_stale(&self, now: SystemTime) -> bool {
        let prices = self.prices.borrow();
        prices.as_ref().is_none_or(|loaded| loaded.is_stale(now))
    }

    /// The Exalted and Chaos Orb rates of the price file.
    pub fn orb_rates(&self) -> Option<og_core::prices::Rates> {
        self.prices.borrow().as_ref()?.file.orb_rates()
    }

    pub fn set_prices(&self, prices: Loaded) {
        *self.prices.borrow_mut() = Some(prices);
    }

    /// Parses item text into its presets and reference price. No request.
    pub fn check(&self, text: &str) -> Result<Checked, CheckError> {
        Ok(self.checked(&self.parse(text)?))
    }

    /// The same, with the stat filters of a search nobody edits: what sets the item's price turned on. `None` for
    /// an item the exchange prices, whose offers give no estimate.
    pub fn check_to_sell(
        &self,
        text: &str,
    ) -> Result<(Checked, Option<Vec<StatFilter>>), CheckError> {
        let item = self.parse(text)?;
        let checked = self.checked(&item);
        let mut stats = checked.presets.active().stats.clone();
        search_what_sells(&mut stats, &item);
        let stats = (!query::uses_exchange(&item, &stats)).then_some(stats);
        Ok((checked, stats))
    }

    fn checked(&self, item: &Item) -> Checked {
        let presets = filters::presets(item, &self.data, &self.options);
        let reference = self.reference(item);
        let search_now =
            reference.is_none() && !matches!(item.rarity, Some(Rarity::Rare | Rarity::Magic));
        Checked {
            item: ItemSummary {
                name: item.base.name.clone(),
                ref_name: item.base.ref_name.clone(),
                category: item.category,
                rarity: item.rarity,
                stack: item.stack_size.map(|stack| stack.value),
            },
            presets,
            reference,
            search_now,
        }
    }

    /// Searches the item with these filters: on the exchange for a stackable with no stat filter on, else a search.
    pub async fn search(
        &self,
        text: &str,
        filters: &ItemFilters,
        stats: &[StatFilter],
        mode: Mode,
    ) -> Result<Found, CheckError> {
        let client = match mode {
            Mode::Now | Mode::More => &self.client,
            Mode::Background => &self.background,
        };
        let more = mode == Mode::More;
        let found = self.search_with(client, text, filters, stats, more).await;
        self.save_limits();
        found
    }

    /// The account's listings without a price, in the background. Needs a session; one the site refuses is forgotten.
    pub async fn own_listings(
        &self,
        account: &str,
        category: Option<&str>,
        oldest_first: bool,
    ) -> Result<SearchResponse, CheckError> {
        let session = self.session.load().ok_or(TradeError::SignInNeeded)?;
        self.check_league(&self.background).await?;
        let found = self
            .background
            .own_listings(&session, &self.league, account, category, oldest_first)
            .await;
        self.save_limits();
        self.forget_if_refused(&found);
        Ok(found?)
    }

    /// Deletes a session that the site no longer takes.
    fn forget_if_refused<R>(&self, answer: &Result<R, TradeError>) {
        if let Err(TradeError::SignInNeeded) = answer
            && let Err(error) = self.session.forget()
        {
            tracing::warn!(%error, "cannot delete the refused session");
        }
    }

    /// Up to 10 of them, with their place in the stash.
    pub async fn fetch_own(
        &self,
        query_id: &str,
        ids: &[String],
    ) -> Result<Vec<OwnListing>, CheckError> {
        let listings = self.background.fetch_own(query_id, ids).await;
        self.save_limits();
        Ok(listings?)
    }

    /// Checks once that the trade site has the league.
    async fn check_league(&self, client: &Client<T>) -> Result<(), CheckError> {
        if !self.league_listed.get() {
            let listed = client.leagues().await?;
            if !listed.iter().any(|l| l.id == self.league) && !is_private(&self.league) {
                return Err(TradeError::LeagueNotListed(self.league.clone()).into());
            }
            self.league_listed.set(true);
        }
        Ok(())
    }

    async fn search_with(
        &self,
        client: &Client<T>,
        text: &str,
        filters: &ItemFilters,
        stats: &[StatFilter],
        more: bool,
    ) -> Result<Found, CheckError> {
        let item = self.parse(text)?;
        let league = &self.league;
        let found = if query::uses_exchange(&item, stats)
            && let Some(request) = query::build_exchange(&item, filters)
        {
            let key = request_key(&request);
            let outcome = match self.recent_exchanges.get(&key, Instant::now()) {
                Some(outcome) => outcome,
                None => {
                    let session = self.session.load().ok_or(TradeError::SignInNeeded)?;
                    self.check_league(client).await?;
                    let outcome =
                        og_core::trade::check::exchange(client, &session, league, &request).await;
                    self.forget_if_refused(&outcome);
                    let outcome = outcome?;
                    self.recent_exchanges
                        .keep(key, outcome.clone(), Instant::now());
                    outcome
                }
            };
            Found::Exchange { request, outcome }
        } else {
            self.check_league(client).await?;
            let request = query::build_search(filters, stats, &self.trade, &self.refs)?;
            let key = request_key(&request);
            let mut outcome = match self.recent_searches.get(&key, Instant::now()) {
                Some(outcome) => outcome,
                None => {
                    let outcome = og_core::trade::check::search(client, league, &request).await?;
                    self.recent_searches
                        .keep(key.clone(), outcome.clone(), Instant::now());
                    outcome
                }
            };
            if more {
                og_core::trade::check::more(client, &mut outcome).await?;
                self.recent_searches.update(&key, outcome.clone());
            }
            // Kalandra estimates no stackable: its listings ask per stack.
            let prices = self.prices.borrow();
            let asks = prices
                .as_ref()
                .filter(|_| item.stack_size.is_none())
                .map(|loaded| {
                    estimate::asks(
                        &outcome.listings,
                        |tag| loaded.file.divines_per(&self.data, tag),
                        SystemTime::now(),
                    )
                });
            let estimate = asks
                .as_ref()
                .and_then(|asks| estimate::estimate(asks, outcome.total));
            let quick_sale = asks.as_deref().and_then(estimate::quick_sale);
            drop(asks);
            Found::Search {
                request: Box::new(request),
                outcome,
                estimate,
                quick_sale,
            }
        };
        Ok(found)
    }

    /// Requests sent to the trade site in the last `window`, at most 10 minutes back.
    pub fn sent_within(&self, window: Duration) -> usize {
        self.client.limiter().sent_within(window)
    }

    /// Saves the rate limits, so the next run starts from them.
    pub fn save_limits(&self) {
        save_limiter(&self.limits_path, self.client.limiter());
    }

    fn parse(&self, text: &str) -> Result<Item<'_>, CheckError> {
        Ok(parser::parse(text, &self.data, self.trade_data.as_ref())?)
    }

    fn reference(&self, item: &Item) -> Option<Reference> {
        let prices = self.prices.borrow();
        let file = &prices.as_ref()?.file;
        let key = prices::price_key(item)?;
        let entry = file.get(&key)?;
        Some(Reference {
            divines: entry.divines,
            category: entry.category.kind,
            details_id: entry.details_id.clone(),
            key,
        })
    }
}

/// What a request asks, to find its recent result; the league is fixed per pricer.
fn request_key(request: &impl Serialize) -> String {
    serde_json::to_string(request).expect("request types serialize")
}

/// The league's price file, from the cache or the price service the config names; private leagues have none.
pub async fn load_prices(config: &Config, dirs: &Dirs) -> Result<Option<Loaded>, CheckError> {
    let Some(service) = &config.price_service else {
        return Ok(None);
    };
    if is_private(&config.league) {
        return Ok(None);
    }
    let transport = HttpTransport::new().map_err(TradeError::from)?;
    Ok(crate::prices::load(
        &transport,
        service,
        &config.league,
        &dirs.prices(),
        SystemTime::now(),
    )
    .await)
}

/// Private leagues are not in the public list: `Name (PL123)`.
pub fn is_private(league: &str) -> bool {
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
    if let Err(error) = write_atomic(path, &state) {
        tracing::warn!(%error, "cannot save the rate limits");
    }
}

/// The trade site's item and stat lists: from the cache, downloaded when older than a day. Without both, the parser
/// runs without the fallback.
async fn trade_data<T: Transport>(
    client: &Client<T>,
    dir: &Path,
) -> Result<Option<TradeData>, CheckError> {
    let lists = [
        (DataList::Items, dir.join("trade-items.json")),
        (DataList::Stats, dir.join("trade-stats.json")),
    ];
    let fresh = lists.iter().all(|(_, path)| {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .is_ok_and(|modified| {
                SystemTime::now()
                    .duration_since(modified)
                    .is_ok_and(|age| age < TRADE_DATA_MAX_AGE)
            })
    });
    let mut bodies = Vec::new();
    for (list, path) in &lists {
        let cached = std::fs::read_to_string(path).ok();
        bodies.push(if fresh {
            cached
        } else {
            refreshed(client, *list, path, cached).await?
        });
    }
    let [Some(items), Some(stats)] = &bodies[..] else {
        return Ok(None);
    };
    match TradeData::from_api(items, stats) {
        Ok(data) => Ok(Some(data)),
        Err(error) => {
            tracing::warn!(%error, "cached trade lists unreadable; parsing without them");
            Ok(None)
        }
    }
}

/// One list, downloaded and cached. The cached one stays when the download fails, does not read or is shorter
/// (QQ10); a download that fails without one is an error.
async fn refreshed<T: Transport>(
    client: &Client<T>,
    list: DataList,
    path: &Path,
    cached: Option<String>,
) -> Result<Option<String>, CheckError> {
    let body = match client.data_list(list).await {
        Ok(body) => body,
        Err(error) if cached.is_some() => {
            tracing::warn!(?list, %error, "trade list download failed; keeping the cached one");
            return Ok(cached);
        }
        Err(error) => return Err(error.into()),
    };
    let known = cached.as_deref().and_then(entries).unwrap_or(0);
    let kept = match entries(&body) {
        Some(count) if count >= known => body,
        found => {
            let Some(cached) = cached else {
                tracing::warn!(?list, "trade list unreadable; parsing without it");
                return Ok(None);
            };
            tracing::warn!(
                ?list,
                ?found,
                known,
                "trade list shorter or unreadable; keeping the cached one"
            );
            cached
        }
    };
    // Written again even when kept: the next download waits a day either way.
    if let Err(error) = write_atomic(path, kept.as_bytes()) {
        tracing::warn!(%error, "cannot cache the trade list");
    }
    Ok(Some(kept))
}

/// Entries in a trade list body (`result[].entries[]`); `None` if it is not one.
fn entries(body: &str) -> Option<usize> {
    let value = serde_json::from_str::<Value>(body).ok()?;
    let groups = value.get("result")?.as_array()?;
    groups
        .iter()
        .map(|group| group.get("entries")?.as_array().map(Vec::len))
        .sum()
}

#[cfg(test)]
mod tests {
    use og_core::trade::replay::Replay;

    use super::*;
    use crate::history::History;
    use crate::test_support::{Recorded, config, dirs, game, price_file, recorded, session};

    #[tokio::test]
    async fn searches_the_active_preset_as_recorded() {
        let transport = Recorded::new(&[
            ("data/leagues", &["leagues"]),
            ("/search/", &["search-rare-helmet-filters"]),
            ("/fetch/", &["fetch-rare-helmet-1", "fetch-rare-helmet-2"]),
        ]);
        let dirs = dirs();
        let pricer = Pricer::new(&transport, &config(true), None, &dirs)
            .await
            .unwrap();
        let text = game("rare");
        let checked = pricer.check(&text).unwrap();
        assert_eq!(checked.item.ref_name, "Kamasan Tiara");
        assert!(checked.reference.is_none());
        let preset = checked.presets.active();
        let Found::Search {
            request,
            outcome,
            estimate,
            ..
        } = pricer
            .search(&text, &preset.item, &preset.stats, Mode::Now)
            .await
            .unwrap()
        else {
            panic!("not a search");
        };
        let recorded: Value =
            serde_json::from_str(&recorded("search-rare-helmet-filters")).unwrap();
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            recorded["request"]["body"]
        );
        assert_eq!(outcome.total, 5901);
        assert!(!outcome.rows.is_empty());
        assert!(estimate.is_none(), "no price file, no estimate");
        // The same search again sends nothing.
        let sent = transport.sent.lock().unwrap().len();
        pricer
            .search(&text, &preset.item, &preset.stats, Mode::Now)
            .await
            .unwrap();
        assert_eq!(transport.sent.lock().unwrap().len(), sent);
        // More listings cost one request, and are kept too.
        for _ in 0..2 {
            let found = if transport.sent.lock().unwrap().len() == sent {
                pricer
                    .search(&text, &preset.item, &preset.stats, Mode::More)
                    .await
            } else {
                pricer
                    .search(&text, &preset.item, &preset.stats, Mode::Now)
                    .await
            };
            let Ok(Found::Search { outcome, .. }) = found else {
                panic!("not a search");
            };
            assert_eq!(outcome.listings.len(), 20);
            assert_eq!(transport.sent.lock().unwrap().len(), sent + 1);
        }
        // Other filters search again; the league is checked once.
        pricer
            .search(&text, &preset.item, &[], Mode::Now)
            .await
            .unwrap();
        assert_eq!(
            (transport.count("/search/"), transport.count("data/leagues")),
            (2, 1)
        );
    }

    #[tokio::test]
    async fn a_price_file_gives_the_estimate_and_the_reference() {
        let transport = Recorded::new(&[
            ("data/leagues", &["leagues"]),
            ("/search/", &["search-rare-helmet-filters"]),
            ("/fetch/", &["fetch-rare-helmet-1", "fetch-rare-helmet-2"]),
        ]);
        let dirs = dirs();
        let pricer = Pricer::new(&transport, &config(true), Some(price_file()), &dirs)
            .await
            .unwrap();
        let text = game("rare");
        let checked = pricer.check(&text).unwrap();
        let preset = checked.presets.active();
        let found = pricer
            .search(&text, &preset.item, &preset.stats, Mode::Now)
            .await;
        let Ok(Found::Search {
            request,
            estimate: Some(estimate),
            quick_sale: Some(quick_sale),
            ..
        }) = &found
        else {
            panic!("no prices");
        };
        assert!(*quick_sale > 0.0 && *quick_sale <= estimate.price);

        // The check log holds what a replay needs, without the sellers' names.
        let dir = dirs.state.join("log");
        let history = History::new(dir.clone());
        history.checked(&text, pricer.league(), pricer.orb_rates(), Ok(&checked));
        history.searched(&preset.item, &preset.stats, found.as_ref());
        let log = std::fs::read_to_string(dir.join("checks.jsonl")).unwrap();
        let lines: Vec<Value> = log
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines[0]["text"], text);
        assert!(lines[0]["rates"]["exalted"].as_f64().unwrap() > 0.0);
        assert_eq!(lines[1]["search"], serde_json::to_value(request).unwrap());
        assert_eq!(lines[1]["listings"].as_array().unwrap().len(), 10);
        assert_eq!(lines[1]["listings"][0]["account"], "seller 1");
        assert!(lines[1]["estimate"]["price"].is_number());
        assert!(!log.contains("Seller01"));
    }

    #[tokio::test]
    async fn a_stackable_goes_to_the_exchange() {
        let transport = Recorded::new(&[
            ("data/leagues", &["leagues"]),
            ("/exchange/", &["exchange-artificers-orb"]),
        ]);
        let dirs = dirs();
        let pricer = Pricer::new(&transport, &config(true), None, &dirs)
            .await
            .unwrap();
        let text = game("currency");
        let preset = pricer.check(&text).unwrap().presets.active().clone();
        let signed_out = pricer
            .search(&text, &preset.item, &preset.stats, Mode::Now)
            .await;
        assert!(matches!(
            signed_out,
            Err(CheckError::Trade(TradeError::SignInNeeded))
        ));
        assert!(transport.sent.lock().unwrap().is_empty());

        SessionFile::new(&dirs.state).save(&session()).unwrap();
        let found = pricer
            .search(&text, &preset.item, &preset.stats, Mode::Now)
            .await
            .unwrap();
        assert!(matches!(found, Found::Exchange { .. }));

        let dir = dirs.state.join("log");
        History::new(dir.clone()).searched(&preset.item, &preset.stats, Ok(&found));
        let log = std::fs::read_to_string(dir.join("checks.jsonl")).unwrap();
        assert!(log.contains("seller 1") && !log.contains("Seller01"));
    }

    #[tokio::test]
    async fn a_session_the_exchange_refuses_is_forgotten() {
        let leagues = r#"{"result":[{"id":"Conquerors of Wraeclast","realm":"poe2"}]}"#;
        let refused = r#"{"error":{"code":8,"message":"Unauthorized"}}"#;
        let site = Replay::default()
            .answer(200, &[], leagues)
            .answer(401, &[], refused);
        let dirs = dirs();
        let file = SessionFile::new(&dirs.state);
        file.save(&session()).unwrap();
        let pricer = Pricer::new(site, &config(true), None, &dirs).await.unwrap();
        let text = game("currency");
        let preset = pricer.check(&text).unwrap().presets.active().clone();
        let found = pricer
            .search(&text, &preset.item, &preset.stats, Mode::Now)
            .await;
        assert!(matches!(
            found,
            Err(CheckError::Trade(TradeError::SignInNeeded))
        ));
        assert!(file.load().is_none());
    }

    #[tokio::test]
    async fn priced_items_rares_and_magic_items_wait_for_the_button() {
        let transport = Recorded::new(&[]);
        let dirs = dirs();
        let pricer = Pricer::new(&transport, &config(true), Some(price_file()), &dirs)
            .await
            .unwrap();
        let orb = game("currency");
        let priced = orb.replace("Artificer's Orb", "Orb of Alchemy");
        let checked = pricer.check(&priced).unwrap();
        assert!(checked.reference.is_some() && !checked.search_now);
        assert_eq!(checked.item.stack, Some(27));
        // Not in the price file: only a search can tell.
        let checked = pricer.check(&orb).unwrap();
        assert!(checked.reference.is_none() && checked.search_now);
        for waits in ["rare", "magic", "waystone", "tablet"] {
            assert!(!pricer.check(&game(waits)).unwrap().search_now, "{waits}");
        }
        // A unique waits only with a price.
        let unique = pricer.check(&game("unique")).unwrap();
        assert_eq!(unique.search_now, unique.reference.is_none());
    }

    #[tokio::test]
    async fn text_that_is_no_item_costs_no_request() {
        let transport = Recorded::new(&[]);
        let dirs = dirs();
        let pricer = Pricer::new(&transport, &config(true), None, &dirs)
            .await
            .unwrap();
        assert!(pricer.check("hello").is_err());
        let preset = filters::Preset {
            kind: filters::PresetKind::Exact,
            item: ItemFilters::new(Default::default()),
            stats: Vec::new(),
        };
        assert!(
            pricer
                .search("hello", &preset.item, &preset.stats, Mode::Now)
                .await
                .is_err()
        );
        assert!(transport.sent.lock().unwrap().is_empty());
    }

    #[test]
    fn private_leagues_are_recognised() {
        assert!(is_private("My League (PL12345)"));
        assert!(!is_private("Fate of the Vaal"));
        assert!(!is_private("Odd (PLx)"));
    }

    #[test]
    fn trade_lists_are_counted_by_entry() {
        let body = r#"{"result":[{"id":"a","entries":[{},{}]},{"id":"b","entries":[{}]}]}"#;
        assert_eq!(entries(body), Some(3));
        assert_eq!(entries(r#"{"result":[]}"#), Some(0));
        for bad in ["<html>", "{}", r#"{"result":[{"id":"a"}]}"#] {
            assert_eq!(entries(bad), None, "{bad}");
        }
    }

    fn list(ids: &[&str]) -> String {
        let entries: Vec<Value> = ids
            .iter()
            .map(|id| serde_json::json!({"id": id, "text": id, "type": id}))
            .collect();
        serde_json::json!({"result": [{"id": "explicit", "entries": entries}]}).to_string()
    }

    /// A day-old cache of both lists with these stat ids, and what the site answers for the items and the stats.
    async fn refreshed_stats(cached: Option<&[&str]>, answers: [&str; 2]) -> (Vec<u8>, bool) {
        let dir = tempfile::tempdir().unwrap();
        let old = SystemTime::now() - 2 * TRADE_DATA_MAX_AGE;
        if let Some(ids) = cached {
            for name in ["trade-items.json", "trade-stats.json"] {
                let path = dir.path().join(name);
                std::fs::write(&path, list(ids)).unwrap();
                std::fs::File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(old)
                    .unwrap();
            }
        }
        let replay = Replay::default()
            .answer(200, &[], answers[0])
            .answer(200, &[], answers[1]);
        let client = Client::new(replay, Limiter::new());
        let data = trade_data(&client, dir.path()).await.unwrap();
        let path = dir.path().join("trade-stats.json");
        let waits = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .is_ok_and(|modified| modified > old);
        let stats = std::fs::read(&path).unwrap_or_default();
        assert_eq!(
            data.is_some(),
            !stats.is_empty(),
            "read only with both lists"
        );
        (stats, waits)
    }

    #[tokio::test]
    async fn a_shorter_or_unreadable_trade_list_keeps_the_cached_one_for_a_day() {
        let (long, short) = (list(&["a", "b"]), list(&["a"]));
        // Longer lists replace the cache.
        let (stats, waits) = refreshed_stats(Some(&["a"]), [&long, &long]).await;
        assert!(stats == long.as_bytes() && waits);
        // A shorter or unreadable one does not, and is not asked for again at the next start.
        for answer in [short.as_str(), "{}"] {
            let (stats, waits) = refreshed_stats(Some(&["a", "b"]), [&long, answer]).await;
            assert!(stats == long.as_bytes() && waits, "{answer}");
        }
        // Nothing cached: an unreadable answer is not written.
        let (stats, _) = refreshed_stats(None, [&long, "{}"]).await;
        assert!(stats.is_empty());
        let (stats, _) = refreshed_stats(None, [&long, &long]).await;
        assert_eq!(stats, long.as_bytes());
    }
}
