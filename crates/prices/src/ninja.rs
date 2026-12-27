// Ported from Kalandra priceService/price_service/ninja.py @ 32381f70 (AGPL-3.0).
//! poe.ninja's PoE 2 economy overviews, one request at a time.

use std::future::Future;
use std::time::Duration;

use og_core::prices::Category;
use og_core::trade::transport::{Method, Request, Transport, TransportError};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;
use url::Url;

pub const BASE_URL: &str = "https://poe.ninja/poe2/api/economy";
/// Wait after each request.
pub const PAUSE: Duration = Duration::from_secs(1);
pub const TIMEOUT: Duration = Duration::from_secs(30);
/// Real sizes are unknown; far above the recorded overviews.
pub const BODY_LIMIT: usize = 16 * 1024 * 1024;
const MAX_SERVER_ERRORS: u32 = 3;
const MAX_RETRY_AFTER: u64 = 24 * 60 * 60;

/// Unreserved characters stay as they are, as Python's `quote(safe="")`.
const QUERY_VALUE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("{url}: HTTP 429{}", retry_text(.retry_after))]
    RateLimited {
        url: String,
        retry_after: Option<Duration>,
    },
    #[error("{url}: HTTP {status}, {MAX_SERVER_ERRORS} server errors in a row{}", retry_text(.retry_after))]
    ServerErrors {
        url: String,
        status: u16,
        retry_after: Option<Duration>,
    },
    #[error("{url}: HTTP {status}")]
    Status { url: String, status: u16 },
    #[error("{url}: {source}")]
    Transport { url: String, source: TransportError },
    #[error("{url}: invalid JSON: {source}")]
    Json {
        url: String,
        source: serde_json::Error,
    },
    #[error("{url}: not a JSON object")]
    NotObject { url: String },
}

impl FetchError {
    /// poe.ninja asked to back off: the run sends no more requests.
    pub fn stops_run(&self) -> bool {
        matches!(self, Self::RateLimited { .. } | Self::ServerErrors { .. })
    }
}

fn retry_text(retry_after: &Option<Duration>) -> String {
    retry_after.map_or_else(String::new, |d| {
        format!(", retry after {} seconds", d.as_secs())
    })
}

/// Waits between requests; tests record the waits instead.
pub trait Pause {
    fn pause(&mut self, duration: Duration) -> impl Future<Output = ()>;
}

pub struct Sleep;

impl Pause for Sleep {
    async fn pause(&mut self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}

pub struct NinjaClient<T, P> {
    transport: T,
    pause: P,
    server_errors: u32,
}

impl<T: Transport, P: Pause> NinjaClient<T, P> {
    pub fn new(transport: T, pause: P) -> Self {
        Self {
            transport,
            pause,
            server_errors: 0,
        }
    }

    /// One category's overview for a league: a JSON object.
    pub async fn overview(
        &mut self,
        league: &str,
        category: &Category,
    ) -> Result<Value, FetchError> {
        let url = overview_url(league, category);
        let result = self.get(url).await;
        self.pause.pause(PAUSE).await;
        result
    }

    async fn get(&mut self, url: Url) -> Result<Value, FetchError> {
        tracing::debug!(%url, "request");
        let request = Request {
            method: Method::Get,
            url: url.clone(),
            body: None,
        };
        let url = url.to_string();
        let response = match self.transport.send(request, BODY_LIMIT).await {
            Ok(response) => response,
            Err(source) => return Err(FetchError::Transport { url, source }),
        };
        let status = response.status;
        self.server_errors = if status >= 500 {
            self.server_errors + 1
        } else {
            0
        };
        let retry_after = || {
            retry_after(
                response
                    .headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
                    .map(|(_, value)| value.as_str()),
            )
        };
        if status == 429 {
            return Err(FetchError::RateLimited {
                url,
                retry_after: retry_after(),
            });
        }
        if self.server_errors >= MAX_SERVER_ERRORS {
            return Err(FetchError::ServerErrors {
                url,
                status,
                retry_after: retry_after(),
            });
        }
        if status != 200 {
            return Err(FetchError::Status { url, status });
        }
        match serde_json::from_slice::<Value>(&response.body) {
            Ok(value) if value.is_object() => Ok(value),
            Ok(_) => Err(FetchError::NotObject { url }),
            Err(source) => Err(FetchError::Json { url, source }),
        }
    }
}

/// The exchange or stash overview of a category.
pub fn overview_url(league: &str, category: &Category) -> Url {
    let kind = if category.exchange {
        "exchange/current/overview"
    } else {
        "stash/current/item/overview"
    };
    let league = utf8_percent_encode(league, QUERY_VALUE);
    let kind_value = utf8_percent_encode(category.kind, QUERY_VALUE);
    Url::parse(&format!(
        "{BASE_URL}/{kind}?league={league}&type={kind_value}"
    ))
    .expect("an encoded query keeps the URL valid")
}

/// `Retry-After` in seconds, at most a day; a date or any other text gives `None`.
pub fn retry_after(header: Option<&str>) -> Option<Duration> {
    let text = header?.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Only digits, so a parse error is an overflow.
    let seconds = text.parse::<u64>().unwrap_or(MAX_RETRY_AFTER);
    Some(Duration::from_secs(seconds.min(MAX_RETRY_AFTER)))
}

#[cfg(test)]
pub mod fake {
    //! A transport for tests: answers by URL fragment and keeps the requested URLs.

    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use og_core::trade::transport::{Request, Response, Transport, TransportError};

    use super::Pause;

    pub type Reply = Result<Response, TransportError>;
    type Routes = Vec<(String, VecDeque<Reply>)>;

    /// Routes are tried in order; a route's last reply repeats. No route: 404. Clones share their state.
    #[derive(Clone, Default)]
    pub struct FakeNinja {
        routes: Arc<Mutex<Routes>>,
        urls: Arc<Mutex<Vec<String>>>,
    }

    impl FakeNinja {
        pub fn route(self, fragment: &str, replies: Vec<Reply>) -> Self {
            self.routes
                .lock()
                .unwrap()
                .push((fragment.to_owned(), replies.into()));
            self
        }

        pub fn urls(&self) -> Vec<String> {
            self.urls.lock().unwrap().clone()
        }
    }

    impl Transport for FakeNinja {
        async fn send(&self, request: Request, _: usize) -> Reply {
            let url = request.url.to_string();
            self.urls.lock().unwrap().push(url.clone());
            let mut routes = self.routes.lock().unwrap();
            let Some((_, replies)) = routes.iter_mut().find(|(f, _)| url.contains(f.as_str()))
            else {
                return Ok(status(404));
            };
            if replies.len() > 1 {
                replies.pop_front().unwrap()
            } else {
                replies[0].clone()
            }
        }
    }

    pub fn reply(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Reply {
        Ok(Response {
            status,
            headers: headers
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
            body: body.to_vec(),
        })
    }

    pub fn status(status: u16) -> Response {
        Response {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn ok(body: &str) -> Reply {
        reply(200, &[], body.as_bytes())
    }

    pub fn fixture(name: &str) -> String {
        let path = format!("{}/tests/fixtures/ninja/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(path).unwrap()
    }

    #[derive(Default)]
    pub struct Recorded(pub Vec<Duration>);

    impl Pause for Recorded {
        async fn pause(&mut self, duration: Duration) {
            self.0.push(duration);
        }
    }

    impl Pause for &mut Recorded {
        async fn pause(&mut self, duration: Duration) {
            self.0.push(duration);
        }
    }
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra priceService/tests/test_ninja.py @ 32381f70 (AGPL-3.0).
    use og_core::prices::CATEGORIES;

    use super::fake::{FakeNinja, Recorded, Reply, ok, reply};
    use super::*;

    fn category(kind: &str) -> &'static Category {
        CATEGORIES.iter().find(|c| c.kind == kind).unwrap()
    }

    fn currency() -> &'static Category {
        category("Currency")
    }

    fn failures() -> Vec<Reply> {
        vec![
            reply(503, &[], b""),
            Err(TransportError::Failed("connection reset".into())),
            Err(TransportError::TooLarge { limit: BODY_LIMIT }),
            ok("not json"),
            ok(r#"{"lines": [NaN]}"#),
            ok(r#"{"lines": [-Infinity]}"#),
            ok(r#"{"lines": [1e999]}"#),
            ok(r#"{"lines": ["\ud800"]}"#),
            ok(&"[".repeat(100_000)),
            ok("[1]"),
        ]
    }

    #[tokio::test]
    async fn requests_the_exchange_and_stash_endpoints_with_an_encoded_league() {
        let fake = FakeNinja::default().route("type=", vec![ok(r#"{"lines": []}"#)]);
        let mut client = NinjaClient::new(fake.clone(), Recorded::default());
        client.overview("Runes of Aldur", currency()).await.unwrap();
        client
            .overview("Runes of Aldur", category("UniqueWeapons"))
            .await
            .unwrap();
        assert_eq!(
            fake.urls(),
            [
                "https://poe.ninja/poe2/api/economy/exchange/current/overview?league=Runes%20of%20Aldur&type=Currency",
                "https://poe.ninja/poe2/api/economy/stash/current/item/overview?league=Runes%20of%20Aldur&type=UniqueWeapons",
            ]
        );
    }

    #[tokio::test]
    async fn waits_after_every_request() {
        let fake = FakeNinja::default().route("type=", vec![reply(500, &[], b""), ok("{}")]);
        let mut pauses = Recorded::default();
        let mut client = NinjaClient::new(fake.clone(), &mut pauses);
        assert!(client.overview("Standard", currency()).await.is_err());
        client.overview("Standard", currency()).await.unwrap();
        assert_eq!(pauses.0, [PAUSE, PAUSE]);
    }

    #[tokio::test]
    async fn a_failed_request_is_an_error() {
        for failure in failures() {
            let label = format!("{failure:?}").chars().take(80).collect::<String>();
            let fake = FakeNinja::default().route("type=Currency", vec![failure]);
            let mut pauses = Recorded::default();
            let mut client = NinjaClient::new(fake.clone(), &mut pauses);
            let error = client.overview("Standard", currency()).await.unwrap_err();
            assert!(!error.stops_run(), "{label}");
            assert_eq!(pauses.0, [PAUSE], "{label}");
        }
    }

    #[tokio::test]
    async fn a_429_stops_the_run() {
        let fake = FakeNinja::default().route(
            "type=Currency",
            vec![ok("{}"), reply(429, &[("retry-after", "120")], b"")],
        );
        let mut pauses = Recorded::default();
        let mut client = NinjaClient::new(fake.clone(), &mut pauses);
        client.overview("Standard", currency()).await.unwrap();
        let error = client.overview("Standard", currency()).await.unwrap_err();
        assert!(matches!(
            error,
            FetchError::RateLimited { retry_after: Some(d), .. } if d == Duration::from_secs(120)
        ));
        assert!(
            error
                .to_string()
                .ends_with("type=Currency: HTTP 429, retry after 120 seconds")
        );
        assert_eq!(pauses.0, [PAUSE, PAUSE]);
    }

    #[tokio::test]
    async fn the_third_server_error_in_a_row_stops_the_run() {
        let fake = FakeNinja::default().route(
            "type=Currency",
            vec![
                ok("{}"),
                reply(503, &[], b""),
                reply(500, &[], b""),
                reply(502, &[("Retry-After", "60")], b""),
            ],
        );
        let mut client = NinjaClient::new(fake.clone(), Recorded::default());
        client.overview("Standard", currency()).await.unwrap();
        for _ in 0..2 {
            let error = client.overview("Standard", currency()).await.unwrap_err();
            assert!(!error.stops_run());
        }
        let error = client.overview("Standard", currency()).await.unwrap_err();
        assert!(matches!(
            error,
            FetchError::ServerErrors { status: 502, retry_after: Some(d), .. } if d == Duration::from_secs(60)
        ));
        assert!(
            error
                .to_string()
                .ends_with("HTTP 502, 3 server errors in a row, retry after 60 seconds")
        );
    }

    #[tokio::test]
    async fn any_other_status_starts_the_count_of_server_errors_again() {
        for other in [ok(r#"{"lines": [2]}"#), reply(404, &[], b"")] {
            let error = || reply(503, &[], b"");
            let fake = FakeNinja::default().route(
                "type=Currency",
                vec![
                    ok(r#"{"lines": [1]}"#),
                    error(),
                    error(),
                    other,
                    error(),
                    error(),
                    ok(r#"{"lines": [3]}"#),
                ],
            );
            let mut client = NinjaClient::new(fake.clone(), Recorded::default());
            for _ in 0..6 {
                if let Err(error) = client.overview("Standard", currency()).await {
                    assert!(!error.stops_run());
                }
            }
            let last = client.overview("Standard", currency()).await.unwrap();
            assert_eq!(last, serde_json::json!({"lines": [3]}));
        }
    }

    #[test]
    fn reads_retry_after_in_seconds_up_to_a_day() {
        let day = Some(Duration::from_secs(86_400));
        let long = "9".repeat(5000);
        let cases = [
            (Some("120"), Some(Duration::from_secs(120))),
            (Some(" 7 "), Some(Duration::from_secs(7))),
            (Some("0"), Some(Duration::ZERO)),
            (Some("86401"), day),
            (Some(long.as_str()), day),
            (None, None),
            (Some(""), None),
            (Some("-5"), None),
            (Some("1.5"), None),
            (Some("Wed, 21 Oct 2026 07:28:00 GMT"), None),
        ];
        for (header, seconds) in cases {
            assert_eq!(retry_after(header), seconds, "{header:?}");
        }
    }
}
