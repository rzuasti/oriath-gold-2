//! One price check, as the panel and `check --json` run it: parse, presets, then the search or the exchange, with
//! the reference price and the estimate.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use og_core::data::{DataError, GameData, TradeData};
use og_core::estimate::{self, Estimate};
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

use crate::config::{self, Config, ConfigError};
use crate::prices::Loaded;
use crate::recent::Recent;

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

/// Where the pricer keeps its files.
#[derive(Debug, Clone)]
pub struct Dirs {
    /// Rate limits.
    pub state: PathBuf,
    /// Trade lists.
    pub cache: PathBuf,
}

impl Dirs {
    pub fn from_xdg() -> Result<Self, ConfigError> {
        Ok(Self {
            state: config::state_dir()?,
            cache: config::cache_dir()?,
        })
    }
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
    recent_searches: Recent<SearchOutcome>,
    recent_exchanges: Recent<ExchangeResult>,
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

    /// The Exalted and Chaos Orb rates of the price file.
    pub fn orb_rates(&self) -> Option<og_core::prices::Rates> {
        self.prices.borrow().as_ref()?.file.orb_rates()
    }

    pub fn set_prices(&self, prices: Loaded) {
        *self.prices.borrow_mut() = Some(prices);
    }

    /// Parses item text into its presets and reference price. No request.
    pub fn check(&self, text: &str) -> Result<Checked, CheckError> {
        let item = self.parse(text)?;
        let presets = filters::presets(&item, &self.data, &self.options);
        let reference = self.reference(&item);
        let search_now =
            reference.is_none() && !matches!(item.rarity, Some(Rarity::Rare | Rarity::Magic));
        Ok(Checked {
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
        })
    }

    /// Searches the item with these filters: on the exchange for a stackable with no stat filter on, else a search.
    pub async fn search(
        &self,
        text: &str,
        filters: &ItemFilters,
        stats: &[StatFilter],
    ) -> Result<Found, CheckError> {
        let found = self
            .search_with(&self.client, text, filters, stats, false)
            .await;
        self.save_limits();
        found
    }

    /// The same search with its next page of listings.
    pub async fn more(
        &self,
        text: &str,
        filters: &ItemFilters,
        stats: &[StatFilter],
    ) -> Result<Found, CheckError> {
        let found = self
            .search_with(&self.client, text, filters, stats, true)
            .await;
        self.save_limits();
        found
    }

    /// The same search, leaving part of every limit to the user's own checks.
    pub async fn search_in_background(
        &self,
        text: &str,
        filters: &ItemFilters,
        stats: &[StatFilter],
    ) -> Result<Found, CheckError> {
        let found = self
            .search_with(&self.background, text, filters, stats, false)
            .await;
        self.save_limits();
        found
    }

    /// The active preset's stat filters, with what sets the item's price turned on for a search nobody edits.
    pub fn stats_that_sell(
        &self,
        text: &str,
        checked: &Checked,
    ) -> Result<Vec<StatFilter>, CheckError> {
        let mut stats = checked.presets.active().stats.clone();
        search_what_sells(&mut stats, &self.parse(text)?);
        Ok(stats)
    }

    /// Whether these filters ask the exchange, whose offers give no estimate.
    pub fn trades_in_bulk(&self, text: &str, stats: &[StatFilter]) -> Result<bool, CheckError> {
        Ok(query::uses_exchange(&self.parse(text)?, stats))
    }

    /// The account's listings without a price, in the background.
    pub async fn own_listings(
        &self,
        account: &str,
        category: Option<&str>,
        oldest_first: bool,
    ) -> Result<SearchResponse, CheckError> {
        self.check_league(&self.background).await?;
        let found = self
            .background
            .own_listings(&self.league, account, category, oldest_first)
            .await;
        self.save_limits();
        Ok(found?)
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
        self.check_league(client).await?;
        let league = &self.league;
        let found = if query::uses_exchange(&item, stats)
            && let Some(request) = query::build_exchange(&item, filters)
        {
            let key = request_key(&request);
            let outcome = match self.recent_exchanges.get(&key, Instant::now()) {
                Some(outcome) => outcome,
                None => {
                    let outcome = og_core::trade::check::exchange(client, league, &request).await?;
                    self.recent_exchanges
                        .keep(key, outcome.clone(), Instant::now());
                    outcome
                }
            };
            Found::Exchange { request, outcome }
        } else {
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

/// The league's price file, when the config names a price service; private leagues have none.
pub async fn load_prices(config: &Config) -> Result<Option<Loaded>, CheckError> {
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
    if let Err(error) = config::write_atomic(path, &state) {
        tracing::warn!(%error, "cannot save the rate limits");
    }
}

/// The trade site's item and stat lists: from the cache, downloaded when older than a day. A failed download or a
/// shorter list keeps the cached one; without any, the parser runs without the fallback.
async fn trade_data<T: Transport>(
    client: &Client<T>,
    dir: &Path,
) -> Result<Option<TradeData>, CheckError> {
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
pub(crate) mod tests {
    use super::*;
    use crate::history::History;
    use std::sync::Mutex;

    use og_core::trade::transport::{Request, Response, TransportError};

    const RECORDED: &str = "../core/tests/fixtures/trade/recorded";

    /// Answers each request with the recorded response whose URL part it contains; the last one repeats.
    struct Recorded {
        routes: Vec<(&'static str, Vec<Response>)>,
        sent: Mutex<Vec<String>>,
    }

    impl Recorded {
        fn new(routes: &[(&'static str, &[&str])]) -> Self {
            let response = |name: &&str| {
                let path = format!("{RECORDED}/{name}.json");
                let recorded: Value =
                    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
                let response = &recorded["response"];
                Response {
                    status: response["status"].as_u64().unwrap() as u16,
                    headers: response["headers"]
                        .as_object()
                        .unwrap()
                        .iter()
                        .map(|(n, v)| (n.clone(), v.as_str().unwrap().to_owned()))
                        .collect(),
                    body: response["body"].to_string().into_bytes(),
                }
            };
            Self {
                routes: routes
                    .iter()
                    .map(|(part, names)| (*part, names.iter().map(response).collect()))
                    .collect(),
                sent: Mutex::new(Vec::new()),
            }
        }
    }

    impl Transport for &Recorded {
        async fn send(&self, request: Request, _: usize) -> Result<Response, TransportError> {
            let url = request.url.to_string();
            let (part, responses) = self
                .routes
                .iter()
                .find(|(part, _)| url.contains(part))
                .unwrap_or_else(|| panic!("no recorded response for {url}"));
            let mut sent = self.sent.lock().unwrap();
            let seen = sent.iter().filter(|u| u.contains(part)).count();
            sent.push(url);
            Ok(responses[seen.min(responses.len() - 1)].clone())
        }
    }

    pub(crate) fn config(smart_defaults: bool) -> Config {
        Config {
            league: "Conquerors of Wraeclast".into(),
            smart_defaults,
            stat_range: 10,
            collapse_by_account: true,
            price_service: None,
            budget_requests: 20,
            budget_seconds: 180,
            game_class: String::new(),
            stash: None,
        }
    }

    /// Folders with empty, fresh trade lists, so nothing is downloaded.
    pub(crate) fn dirs(name: &str) -> Dirs {
        let root = std::env::temp_dir().join(format!("og-pricer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        for list in ["trade-items.json", "trade-stats.json"] {
            std::fs::write(root.join(list), r#"{"result":[]}"#).unwrap();
        }
        Dirs {
            state: root.clone(),
            cache: root,
        }
    }

    fn game(name: &str) -> String {
        std::fs::read_to_string(format!("../core/tests/fixtures/game/{name}.txt")).unwrap()
    }

    pub(crate) fn price_file() -> Loaded {
        let body = include_bytes!("../../prices/tests/fixtures/price_file.json");
        Loaded {
            file: og_core::prices::PriceFile::parse(body).unwrap(),
            downloaded: SystemTime::now(),
        }
    }

    #[tokio::test]
    async fn searches_the_active_preset_as_recorded() {
        let transport = Recorded::new(&[
            ("data/leagues", &["leagues"]),
            ("/search/", &["search-rare-helmet-filters"]),
            ("/fetch/", &["fetch-rare-helmet-1", "fetch-rare-helmet-2"]),
        ]);
        let pricer = Pricer::new(&transport, &config(true), None, &dirs("helmet"))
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
            .search(&text, &preset.item, &preset.stats)
            .await
            .unwrap()
        else {
            panic!("not a search");
        };
        let recorded: Value = serde_json::from_str(
            &std::fs::read_to_string(format!("{RECORDED}/search-rare-helmet-filters.json"))
                .unwrap(),
        )
        .unwrap();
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
            .search(&text, &preset.item, &preset.stats)
            .await
            .unwrap();
        assert_eq!(transport.sent.lock().unwrap().len(), sent);
        // More listings cost one request, and are kept too.
        for _ in 0..2 {
            let found = if transport.sent.lock().unwrap().len() == sent {
                pricer.more(&text, &preset.item, &preset.stats).await
            } else {
                pricer.search(&text, &preset.item, &preset.stats).await
            };
            let Ok(Found::Search { outcome, .. }) = found else {
                panic!("not a search");
            };
            assert_eq!(outcome.listings.len(), 20);
            assert_eq!(transport.sent.lock().unwrap().len(), sent + 1);
        }
        // Other filters search again; the league is checked once.
        pricer.search(&text, &preset.item, &[]).await.unwrap();
        let sent = transport.sent.lock().unwrap();
        let count = |part: &str| sent.iter().filter(|u| u.contains(part)).count();
        assert_eq!((count("/search/"), count("data/leagues")), (2, 1));
    }

    #[tokio::test]
    async fn a_price_file_gives_the_estimate_and_the_reference() {
        let transport = Recorded::new(&[
            ("data/leagues", &["leagues"]),
            ("/search/", &["search-rare-helmet-filters"]),
            ("/fetch/", &["fetch-rare-helmet-1", "fetch-rare-helmet-2"]),
        ]);
        let pricer = Pricer::new(
            &transport,
            &config(true),
            Some(price_file()),
            &dirs("estimate"),
        )
        .await
        .unwrap();
        let text = game("rare");
        let checked = pricer.check(&text).unwrap();
        let preset = checked.presets.active();
        let found = pricer.search(&text, &preset.item, &preset.stats).await;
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
        let dir = dirs("history").state;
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
        let pricer = Pricer::new(&transport, &config(true), None, &dirs("exchange"))
            .await
            .unwrap();
        let text = game("currency");
        let preset = pricer.check(&text).unwrap().presets.active().clone();
        let found = pricer
            .search(&text, &preset.item, &preset.stats)
            .await
            .unwrap();
        assert!(matches!(found, Found::Exchange { .. }));

        let dir = dirs("history-exchange").state;
        History::new(dir.clone()).searched(&preset.item, &preset.stats, Ok(&found));
        let log = std::fs::read_to_string(dir.join("checks.jsonl")).unwrap();
        assert!(log.contains("seller 1") && !log.contains("Seller01"));
    }

    #[tokio::test]
    async fn priced_items_rares_and_magic_items_wait_for_the_button() {
        let transport = Recorded::new(&[]);
        let pricer = Pricer::new(
            &transport,
            &config(true),
            Some(price_file()),
            &dirs("search-now"),
        )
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
        let pricer = Pricer::new(&transport, &config(true), None, &dirs("none"))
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
                .search("hello", &preset.item, &preset.stats)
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
        assert_eq!(entries(body), 3);
        assert_eq!(entries("<html>"), 0);
    }
}
