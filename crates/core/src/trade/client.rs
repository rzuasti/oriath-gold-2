// Ported from Exiled Exchange 2 renderer/src/web/price-check/trade/pathofexile-trade.ts (requestTradeResultList,
// requestResults), pathofexile-bulk.ts (requestTradeResultList) and renderer/src/web/background/Leagues.ts,
// TradeData.ts (the requests) @ a025aebe (MIT).
//! Requests to the trade site, each through the rate limiter; responses checked as untrusted input.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use url::Url;

use super::api::{
    ErrorBody, ExchangeRequest, ExchangeResponse, FetchResponse, League, LeaguesResponse, Listing,
    Offer, SearchRequest, SearchResponse,
};
use super::limiter::{Endpoint, Headers, Limiter, RateLimited, Share, seconds_left};
use super::own::{self, OwnListing};
use super::transport::{Method, Request, Session, Transport, TransportError};

const SITE: &str = "https://www.pathofexile.com";
/// A search that would wait this long is refused instead (EE2's threshold): the panel counts down.
pub const SEARCH_WAIT_LIMIT: Duration = Duration::from_millis(1500);
/// Listings per fetch request (the site's maximum).
pub const FETCH_PAGE: usize = 10;
const BODY_LIMIT: usize = 4 * 1024 * 1024;
/// The stat list is about 1 MB today.
const DATA_BODY_LIMIT: usize = 8 * 1024 * 1024;
/// A search id is the packed query, so it grows with the filters.
const MAX_ID_LENGTH: usize = 4096;
/// The site's error code for a query over the limit, which is lower for visitors.
const TOO_COMPLEX: u32 = 2;

#[derive(Debug, thiserror::Error)]
pub enum TradeError {
    #[error("rate limited for {} s", seconds_left(.until))]
    RateLimited {
        until: SystemTime,
        /// The site refused a request, rather than our limiter holding it back.
        by_site: bool,
    },
    #[error("trade site error {code} (HTTP {status}): {message}")]
    Site {
        status: u16,
        code: u32,
        message: String,
    },
    #[error("trade site answered HTTP {status} without JSON (maintenance or a browser check)")]
    NotJson { status: u16 },
    #[error("trade site answered HTTP {status}")]
    UnexpectedStatus { status: u16 },
    #[error("trade site sent a search id that is empty, too long or has unexpected characters")]
    BadId,
    #[error("unexpected trade site response: {0}")]
    BadResponse(#[from] serde_json::Error),
    #[error("the trade site answers this only for a signed-in user")]
    SignInNeeded,
    #[error("league {0:?} is not on the trade site")]
    LeagueNotListed(String),
    #[error(transparent)]
    Transport(#[from] TransportError),
}

impl From<RateLimited> for TradeError {
    fn from(limited: RateLimited) -> Self {
        Self::RateLimited {
            until: limited.until,
            by_site: false,
        }
    }
}

pub struct Client<T> {
    transport: Arc<T>,
    limiter: Arc<Limiter>,
    share: Share,
    /// Nobody waits for its answers: a page of listings waits its turn instead of being refused.
    patient: bool,
}

impl<T: Transport> Client<T> {
    pub fn new(transport: T, limiter: Limiter) -> Self {
        Self {
            transport: Arc::new(transport),
            limiter: Arc::new(limiter),
            share: Share::ALL,
            patient: false,
        }
    }

    /// A client over the same limiter for requests nobody waits for: it fills only `share` of the limits.
    pub fn within(&self, share: Share) -> Self {
        Self {
            transport: Arc::clone(&self.transport),
            limiter: Arc::clone(&self.limiter),
            share,
            patient: true,
        }
    }

    pub fn limiter(&self) -> &Limiter {
        &self.limiter
    }

    /// The trade site's PoE 2 leagues.
    pub async fn leagues(&self) -> Result<Vec<League>, TradeError> {
        let url = api_url(&["data", "leagues"]);
        let body = self.send(Endpoint::Leagues, url, None, None).await?;
        let leagues: LeaguesResponse = serde_json::from_slice(&body)?;
        Ok(leagues
            .result
            .into_iter()
            .filter(|league| league.realm.as_deref().is_none_or(|realm| realm == "poe2"))
            .collect())
    }

    /// The body of `data/items` or `data/stats`, for [`crate::data::TradeData::from_api`].
    pub async fn data_list(&self, list: DataList) -> Result<String, TradeError> {
        let name = match list {
            DataList::Items => "items",
            DataList::Stats => "stats",
        };
        let url = api_url(&["data", name]);
        let body = self.send(Endpoint::Data, url, None, None).await?;
        String::from_utf8(body).map_err(|_| TradeError::NotJson { status: 200 })
    }

    /// Searches; refused when the limiter would make it wait [`SEARCH_WAIT_LIMIT`] or more.
    pub async fn search(
        &self,
        league: &str,
        request: &SearchRequest,
    ) -> Result<SearchResponse, TradeError> {
        self.search_body(league, request, None).await
    }

    async fn search_body(
        &self,
        league: &str,
        request: &impl Serialize,
        session: Option<&Session>,
    ) -> Result<SearchResponse, TradeError> {
        let url = api_url(&["search", league]);
        let body = self
            .send(Endpoint::Search, url, Some(json(request)), session)
            .await?;
        let mut response: SearchResponse = serde_json::from_slice(&body)?;
        if !valid_id(&response.id) {
            return Err(TradeError::BadId);
        }
        response.result.retain(|id| {
            let valid = valid_id(id);
            if !valid {
                tracing::warn!("listing id with unexpected characters dropped");
            }
            valid
        });
        Ok(response)
    }

    /// The listings of up to [`FETCH_PAGE`] ids of a search, in order; gone listings are left out. Refused like a
    /// search, unless nobody waits for it.
    pub async fn fetch(&self, query_id: &str, ids: &[String]) -> Result<Vec<Listing>, TradeError> {
        let Some(body) = self.fetch_body(query_id, ids).await? else {
            return Ok(Vec::new());
        };
        let response: FetchResponse = serde_json::from_slice(&body)?;
        Ok(response.listings())
    }

    /// `None` when no id is one the site gives.
    async fn fetch_body(
        &self,
        query_id: &str,
        ids: &[String],
    ) -> Result<Option<Vec<u8>>, TradeError> {
        let ids: Vec<&str> = ids
            .iter()
            .map(String::as_str)
            .filter(|id| valid_id(id))
            .take(FETCH_PAGE)
            .collect();
        if ids.is_empty() || !valid_id(query_id) {
            return Ok(None);
        }
        let mut url = api_url(&["fetch", &ids.join(",")]);
        url.query_pairs_mut().append_pair("query", query_id);
        Ok(Some(self.send(Endpoint::Fetch, url, None, None).await?))
    }

    /// Searches an account's listings without a price, of one of [`own::CATEGORIES`] or all, newest or oldest first.
    /// The site answers it only for a signed-in user.
    pub async fn own_listings(
        &self,
        session: &Session,
        league: &str,
        account: &str,
        category: Option<&str>,
        oldest_first: bool,
    ) -> Result<SearchResponse, TradeError> {
        let request = own::search(account, category, oldest_first);
        match self.search_body(league, &request, Some(session)).await {
            // What a visitor gets, so the session is no longer valid. A search by kind may be over the user's limit.
            Err(TradeError::Site {
                code: TOO_COMPLEX, ..
            }) if category.is_none() => Err(TradeError::SignInNeeded),
            found => found,
        }
    }

    /// The listings of up to [`FETCH_PAGE`] ids that are still for sale without a price, with their place in the
    /// stash.
    pub async fn fetch_own(
        &self,
        query_id: &str,
        ids: &[String],
    ) -> Result<Vec<OwnListing>, TradeError> {
        let Some(body) = self.fetch_body(query_id, ids).await? else {
            return Ok(Vec::new());
        };
        own::read(&body).map_err(Into::into)
    }

    /// Bulk exchange offers, as listed; refused like a search. The site answers it only for a signed-in user.
    pub async fn exchange(
        &self,
        session: &Session,
        league: &str,
        request: &ExchangeRequest,
    ) -> Result<ExchangeOutcome, TradeError> {
        let url = api_url(&["exchange", league]);
        let body = self
            .send(Endpoint::Exchange, url, Some(json(request)), Some(session))
            .await
            .map_err(|error| match error {
                TradeError::Site { status: 401, .. } => TradeError::SignInNeeded,
                error => error,
            })?;
        let response: ExchangeResponse = serde_json::from_slice(&body)?;
        if !valid_id(&response.id) {
            return Err(TradeError::BadId);
        }
        Ok(ExchangeOutcome {
            query_id: response.id,
            total: response.total,
            offers: response
                .result
                .into_iter()
                .filter_map(|listing| listing.offer())
                .collect(),
        })
    }

    /// How long a request of `endpoint` may wait for the limits before it is refused instead.
    fn wait_limit(&self, endpoint: Endpoint) -> Option<Duration> {
        match endpoint {
            // A few per start, and nothing works without them.
            Endpoint::Leagues | Endpoint::Data => None,
            // Refusing a page would waste the search it belongs to.
            Endpoint::Fetch if self.patient => None,
            Endpoint::Search | Endpoint::Fetch | Endpoint::Exchange => Some(SEARCH_WAIT_LIMIT),
        }
    }

    /// Sends a GET, or a POST of `body`, through the limiter; the answer's JSON body.
    async fn send(
        &self,
        endpoint: Endpoint,
        url: Url,
        body: Option<Vec<u8>>,
        session: Option<&Session>,
    ) -> Result<Vec<u8>, TradeError> {
        let method = match body {
            Some(_) => Method::Post,
            None => Method::Get,
        };
        let body_limit = match endpoint {
            Endpoint::Data => DATA_BODY_LIMIT,
            _ => BODY_LIMIT,
        };
        let permit = self
            .limiter
            .acquire_within(self.share, endpoint, self.wait_limit(endpoint))
            .await?;
        tracing::debug!(?endpoint, path = url.path(), "trade request");
        // On a transport error the permit is dropped unfinished: the endpoint is free again.
        let response = self
            .transport
            .send(
                Request {
                    method,
                    url,
                    body,
                    session: session.cloned(),
                },
                body_limit,
            )
            .await?;
        let headers = Headers::new(
            response
                .headers
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str())),
        );
        let restricted = permit.finish(&headers);
        let status = response.status;
        tracing::debug!(?endpoint, status, "trade response");
        if status == 429 {
            log_rate_limited(endpoint, &response.headers);
            let sent =
                [1, 2, 3, 5, 10].map(|m| self.limiter.sent_within(Duration::from_secs(m * 60)));
            tracing::warn!(?sent, "requests sent in the last 1, 2, 3, 5 and 10 minutes");
            return Err(TradeError::RateLimited {
                until: restricted.unwrap_or_else(SystemTime::now),
                by_site: true,
            });
        }
        if let Ok(ErrorBody { error }) = serde_json::from_slice::<ErrorBody>(&response.body) {
            return Err(TradeError::Site {
                status,
                code: error.code,
                message: error.message,
            });
        }
        if serde_json::from_slice::<serde::de::IgnoredAny>(&response.body).is_err() {
            return Err(TradeError::NotJson { status });
        }
        if !(200..300).contains(&status) {
            return Err(TradeError::UnexpectedStatus { status });
        }
        Ok(response.body)
    }
}

/// Logs what the site says about a refused request: the limits only, no other header.
fn log_rate_limited(endpoint: Endpoint, headers: &[(String, String)]) {
    let said: Vec<String> = headers
        .iter()
        .filter(|(name, _)| {
            let name = name.to_ascii_lowercase();
            name.starts_with("x-rate-limit-") || name == "retry-after" || name == "server"
        })
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    tracing::warn!(?endpoint, ?said, "rate limited by the site");
}

/// The trade site's lists of item types and stats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataList {
    Items,
    Stats,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExchangeOutcome {
    pub query_id: String,
    pub total: u32,
    pub offers: Vec<Offer>,
}

/// `https://www.pathofexile.com/api/trade2/<segments>`, each segment percent-encoded.
fn api_url(segments: &[&str]) -> Url {
    let mut url = Url::parse(SITE).expect("valid base URL");
    url.path_segments_mut()
        .expect("base URL has a path")
        .extend(["api", "trade2"])
        .extend(segments);
    url
}

/// The page of a search or an exchange on the trade site, for the browser.
pub fn site_url(exchange: bool, league: &str, query_id: &str) -> Url {
    let kind = if exchange { "exchange" } else { "search" };
    let mut url = Url::parse(SITE).expect("valid base URL");
    url.path_segments_mut()
        .expect("base URL has a path")
        .extend(["trade2", kind, "poe2", league, query_id]);
    url
}

fn json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).expect("request types serialize")
}

/// Ids from the site go into URLs: only letters, digits, `-` and `_` (URL-safe base64) are taken.
fn valid_id(id: &str) -> bool {
    (1..=MAX_ID_LENGTH).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trade::api::{Filters, OptionValue, Query, Sort, StatGroup};
    use crate::trade::replay::{Replay, recorded};

    fn client(replay: Replay) -> Client<Replay> {
        Client::new(replay, Limiter::new())
    }

    fn search_request() -> SearchRequest {
        SearchRequest {
            query: Query {
                status: OptionValue::new("securable"),
                name: None,
                item_type: Some("Rider Bow".into()),
                stats: vec![StatGroup::and()],
                filters: Filters::default(),
            },
            sort: Sort::default(),
        }
    }

    fn session() -> Session {
        Session::parse(&"a1".repeat(16)).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn search_encodes_the_league_and_keeps_plain_ids() {
        let replay = Replay::default().answer(
            200,
            &[],
            r#"{"id":"H4s-Ab_12","result":["a1","b/2","c,3","d4"],"total":4}"#,
        );
        let client = client(replay);
        let response = client
            .search("Fate of the Vaal (PL1)", &search_request())
            .await
            .unwrap();
        assert_eq!(response.id, "H4s-Ab_12");
        assert_eq!(response.result, ["a1", "d4"]);
        let requests = client.transport.requests.lock().unwrap();
        assert_eq!(
            requests[0].url.as_str(),
            "https://www.pathofexile.com/api/trade2/search/Fate%20of%20the%20Vaal%20(PL1)"
        );
        assert_eq!(
            String::from_utf8(requests[0].body.clone().unwrap()).unwrap(),
            r#"{"query":{"status":{"option":"securable"},"type":"Rider Bow","stats":[{"type":"and","filters":[]}]},"sort":{"price":"asc"}}"#
        );
    }

    #[tokio::test(start_paused = true)]
    async fn takes_the_long_id_of_a_search_with_many_filters() {
        // The id is the packed query: an item with nine modifiers gave 536 characters.
        let long = "a".repeat(536);
        let too_long = "a".repeat(MAX_ID_LENGTH + 1);
        let body = |id: &str| format!(r#"{{"id":"{id}","result":["a1"],"total":1}}"#);
        let replay =
            Replay::default()
                .answer(200, &[], &body(&long))
                .answer(200, &[], &body(&too_long));
        let client = client(replay);
        let request = search_request();
        let response = client.search("Standard", &request).await.unwrap();
        assert_eq!(response.id, long);
        let error = client.search("Standard", &request).await.unwrap_err();
        assert!(matches!(error, TradeError::BadId), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn fetch_reads_listings_and_leaves_out_gone_ones() {
        let recorded = include_str!("../../tests/fixtures/trade/fetch.json");
        let mut body: serde_json::Value = serde_json::from_str(recorded).unwrap();
        // One listing gone since the search, and one that is not a listing.
        let result = body["result"].as_array_mut().unwrap();
        result.insert(1, serde_json::Value::Null);
        result.insert(3, serde_json::json!({ "id": 5 }));
        let replay = Replay::default().answer(200, &[], &body.to_string());
        let client = client(replay);
        let ids: Vec<String> = (0..12).map(|i| format!("id{i}")).collect();
        let listings = client.fetch("Q1", &ids).await.unwrap();
        assert_eq!(listings.len(), 21);
        let first = &listings[0];
        assert_eq!(first.account, "Seller01#0001");
        assert_eq!(
            first
                .price
                .as_ref()
                .map(|p| (p.amount, p.currency.as_str())),
            Some((2.0, "regal"))
        );
        assert!(first.instant_buyout);
        let url = &client.transport.requests.lock().unwrap()[0].url;
        assert_eq!(
            url.path(),
            "/api/trade2/fetch/id0,id1,id2,id3,id4,id5,id6,id7,id8,id9"
        );
        assert_eq!(url.query(), Some("query=Q1"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_429_reports_until_when() {
        let replay = Replay::default().answer(
            429,
            &[
                ("Retry-After", "60"),
                ("X-Rate-Limit-Policy", "trade-search-request-limit"),
                ("X-Rate-Limit-Rules", "Ip"),
                ("X-Rate-Limit-Ip", "5:10:60"),
                ("X-Rate-Limit-Ip-State", "6:10:60"),
            ],
            r#"{"error":{"code":3,"message":"Rate limit exceeded"}}"#,
        );
        let client = client(replay);
        let error = client
            .search("Standard", &search_request())
            .await
            .unwrap_err();
        assert!(matches!(error, TradeError::RateLimited { .. }), "{error}");
        let text = error.to_string();
        assert!(
            text.starts_with("rate limited for ") && text.ends_with(" s"),
            "{text}"
        );
        // The next search is refused without a request.
        let error = client
            .search("Standard", &search_request())
            .await
            .unwrap_err();
        assert!(matches!(error, TradeError::RateLimited { .. }));
        assert_eq!(client.transport.requests.lock().unwrap().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_exchange_asks_for_a_sign_in() {
        let refused = r#"{"error":{"code":8,"message":"Unauthorized"}}"#;
        let client = client(Replay::default().answer(401, &[], refused));
        let request = ExchangeRequest::new(vec!["divine".into()], vec!["fox-idol".into()], None);
        let error = client
            .exchange(&session(), "Standard", &request)
            .await
            .unwrap_err();
        assert!(matches!(error, TradeError::SignInNeeded), "{error}");
        assert!(
            client.transport.requests.lock().unwrap()[0]
                .session
                .is_some()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_account_search_is_signed_in_but_no_other_search() {
        let refused = r#"{"error":{"code":2,"message":"Query is too complex."}}"#;
        let found = r#"{"id":"Q1","result":["a1"],"total":1}"#;
        let replay = Replay::default()
            .answer(200, &[], found)
            .answer(200, &[], r#"{"result":[null]}"#)
            .answer(200, &[], found)
            .answer(400, &[], refused)
            .answer(400, &[], refused);
        let client = client(replay);
        let session = session();
        let own = |category| client.own_listings(&session, "Standard", "Name#1", category, false);
        own(None).await.unwrap();
        client.fetch_own("Q1", &["a1".to_owned()]).await.unwrap();
        client.search("Standard", &search_request()).await.unwrap();
        let error = own(None).await.unwrap_err();
        assert!(matches!(error, TradeError::SignInNeeded), "{error}");
        let error = own(Some("weapon")).await.unwrap_err();
        assert!(matches!(error, TradeError::Site { .. }), "{error}");
        let requests = client.transport.requests.lock().unwrap();
        let signed: Vec<bool> = requests.iter().map(|r| r.session.is_some()).collect();
        assert_eq!(signed, [true, false, false, true, true]);
    }

    #[tokio::test(start_paused = true)]
    async fn errors_are_told_apart() {
        let replay = Replay::default()
            .answer(
                400,
                &[],
                r#"{"error":{"code":2,"message":"Query is too complex."}}"#,
            )
            .answer(503, &[], "<html>Maintenance</html>")
            .answer(500, &[], "{}")
            .answer(200, &[], r#"{"unexpected":true}"#)
            .fail()
            .answer(
                200,
                &[],
                r#"{"result":[{"id":"Standard","realm":"poe2"},{"id":"X","realm":"pc"}]}"#,
            );
        let client = client(replay);
        let request = search_request();
        let search = || client.search("Standard", &request);
        match search().await.unwrap_err() {
            TradeError::Site { code, message, .. } => {
                assert_eq!((code, message.as_str()), (2, "Query is too complex."));
            }
            other => panic!("{other}"),
        }
        assert!(matches!(
            search().await.unwrap_err(),
            TradeError::NotJson { status: 503 }
        ));
        assert!(matches!(
            search().await.unwrap_err(),
            TradeError::UnexpectedStatus { status: 500 }
        ));
        assert!(matches!(
            search().await.unwrap_err(),
            TradeError::BadResponse(_)
        ));
        assert!(matches!(
            client.leagues().await.unwrap_err(),
            TradeError::Transport(_)
        ));
        // The failed request freed the endpoint: the next one goes out.
        let leagues = client.leagues().await.unwrap();
        assert_eq!(
            leagues.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            ["Standard"]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn html_with_success_status_is_not_json() {
        let replay = Replay::default().answer(200, &[], "<html>Just a moment...</html>");
        let error = client(replay).leagues().await.unwrap_err();
        assert!(
            matches!(error, TradeError::NotJson { status: 200 }),
            "{error}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn recorded_search_fetch_and_exchange_replay() {
        let fixture = |name| {
            std::fs::read_to_string(format!("tests/fixtures/trade/recorded/{name}.json")).unwrap()
        };
        let mut replay = Replay::default();
        for name in [
            "leagues",
            "search-rare-helmet",
            "fetch-rare-helmet-1",
            "fetch-rare-helmet-2",
            "exchange-artificers-orb",
        ] {
            replay = recorded(replay, &fixture(name));
        }
        let client = client(replay);
        let league = "Conquerors of Wraeclast";
        assert!(
            client
                .leagues()
                .await
                .unwrap()
                .iter()
                .any(|l| l.id == league)
        );
        let search = client.search(league, &search_request()).await.unwrap();
        // The site sent 50 ids (EE2 assumes up to 100).
        assert_eq!(search.result.len(), 50);
        let mut listings = Vec::new();
        for page in search.result.chunks(FETCH_PAGE).take(2) {
            listings.extend(client.fetch(&search.id, page).await.unwrap());
        }
        assert_eq!(listings.len(), 20);
        assert!(listings.iter().all(|l| l.account.starts_with("Seller")));
        let request = ExchangeRequest::new(vec!["divine".into()], vec!["artificers".into()], None);
        let exchange = client.exchange(&session(), league, &request).await.unwrap();
        assert_eq!((exchange.total, exchange.offers.len()), (85, 80));
        // The limiter learned the site's policies from the recorded headers.
        let state = client.limiter().state();
        let mut policies: Vec<_> = state.policies.iter().map(|p| p.name.as_str()).collect();
        policies.sort();
        assert_eq!(
            policies,
            [
                "trade-exchange-request-limit",
                "trade-fetch-request-limit",
                "trade-search-request-limit"
            ]
        );
    }

    // Recorded: an exchange with no offers answers `"result": []`.
    #[tokio::test(start_paused = true)]
    async fn an_exchange_without_offers_is_empty() {
        let replay = Replay::default().answer(
            200,
            &[],
            r#"{"complexity":null,"id":"H4sI-x_y","result":[],"total":0}"#,
        );
        let request = ExchangeRequest::new(vec!["divine".into()], vec!["artificers".into()], None);
        let outcome = client(replay)
            .exchange(&session(), "Standard", &request)
            .await
            .unwrap();
        assert_eq!((outcome.total, outcome.offers.len()), (0, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn exchange_keeps_offers_that_make_sense() {
        let offer = |currency: &str, pays: f64, items: f64| {
            serde_json::json!({ "listing": {
                "indexed": "2026-12-27T10:00:00Z",
                "account": { "name": "Seller01#0001" },
                "offers": [{ "exchange": { "currency": currency, "amount": pays },
                             "item": { "currency": "divine", "amount": items, "stock": 40 } }],
            }})
        };
        let body = serde_json::json!({
            "id": "Ex1", "total": 3,
            "result": { "a": offer("exalted", 150.0, 1.0), "b": offer("chaos", 0.0, 1.0), "c": offer("chaos", 20.0, 0.0) },
        });
        let replay = Replay::default().answer(200, &[], &body.to_string());
        let client = client(replay);
        let request = ExchangeRequest::new(
            vec!["exalted".into(), "chaos".into()],
            vec!["divine".into()],
            None,
        );
        let outcome = client
            .exchange(&session(), "Standard", &request)
            .await
            .unwrap();
        assert_eq!(outcome.total, 3);
        assert_eq!(outcome.offers.len(), 1);
        assert_eq!(
            (outcome.offers[0].pays, outcome.offers[0].stock),
            (150.0, 40)
        );
    }
}
