//! How requests reach the trade site and the other HTTPS services: a trait, so tests replay recorded responses;
//! reqwest in the binaries.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use url::Url;

/// An HTTP request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: Url,
    /// JSON body of a POST.
    pub body: Option<Vec<u8>>,
    /// Sends the request as the signed-in user.
    pub session: Option<Session>,
}

/// The trade site's session cookie: whoever has it is signed in as the user, so it is never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Session(String);

impl Session {
    /// The cookie's name on the site.
    pub const COOKIE: &str = "POESESSID";

    /// Reads the cookie's value; `None` when it does not look like one.
    pub fn parse(text: &str) -> Option<Self> {
        let value = text.trim();
        let valid = value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit());
        valid.then(|| Self(value.to_owned()))
    }

    /// The value, to send or to save.
    pub fn secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session(hidden)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("response larger than {limit} bytes")]
    TooLarge { limit: usize },
    #[error("{0}")]
    Failed(String),
}

/// The longest `Retry-After` taken at its word.
const MAX_RETRY_AFTER: u64 = 24 * 60 * 60;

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

pub trait Transport: Send + Sync {
    fn send(
        &self,
        request: Request,
        body_limit: usize,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send;
}

impl<T: Transport> Transport for &T {
    fn send(
        &self,
        request: Request,
        body_limit: usize,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send {
        (**self).send(request, body_limit)
    }
}

impl<T: Transport> Transport for std::sync::Arc<T> {
    fn send(
        &self,
        request: Request,
        body_limit: usize,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send {
        (**self).send(request, body_limit)
    }
}

/// HTTPS only: short timeouts, no redirects, no cookies but a request's own session, a fixed User-Agent, a
/// body limit counted after gzip.
pub struct HttpTransport {
    client: reqwest::Client,
}

impl HttpTransport {
    pub fn new() -> Result<Self, TransportError> {
        Self::with(
            concat!(
                "oriath-gold/",
                env!("CARGO_PKG_VERSION"),
                " (+",
                env!("CARGO_PKG_REPOSITORY"),
                ")"
            ),
            Duration::from_secs(15),
        )
    }

    /// The same client with another User-Agent and overall timeout.
    pub fn with(user_agent: &str, timeout: Duration) -> Result<Self, TransportError> {
        Self::build(user_agent, timeout, true)
    }

    fn build(
        user_agent: &str,
        timeout: Duration,
        https_only: bool,
    ) -> Result<Self, TransportError> {
        let client = reqwest::Client::builder()
            .user_agent(user_agent)
            .connect_timeout(Duration::from_secs(5))
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .https_only(https_only)
            .build()
            .map_err(|e| TransportError::Failed(e.to_string()))?;
        Ok(Self { client })
    }
}

impl Transport for HttpTransport {
    async fn send(&self, request: Request, body_limit: usize) -> Result<Response, TransportError> {
        let failed = |e: reqwest::Error| TransportError::Failed(e.without_url().to_string());
        let mut builder = match request.method {
            Method::Get => self.client.get(request.url),
            Method::Post => self.client.post(request.url),
        }
        .header(reqwest::header::ACCEPT, "application/json");
        if let Some(body) = request.body {
            builder = builder
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body);
        }
        if let Some(session) = request.session {
            let cookie = format!("{}={}", Session::COOKIE, session.secret());
            let mut cookie =
                reqwest::header::HeaderValue::from_str(&cookie).expect("a session is plain ASCII");
            cookie.set_sensitive(true);
            builder = builder.header(reqwest::header::COOKIE, cookie);
        }
        let mut response = builder.send().await.map_err(failed)?;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
            })
            .collect();
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(failed)? {
            if body.len() + chunk.len() > body_limit {
                return Err(TransportError::TooLarge { limit: body_limit });
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Response {
            status,
            headers,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// `{"ok":true}`, gzipped.
    const GZIP_OK: &[u8] = &[
        31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 171, 86, 202, 207, 86, 178, 42, 41, 42, 77, 173, 5, 0,
        144, 95, 212, 167, 11, 0, 0, 0,
    ];
    /// 4096 times `a`, gzipped to 40 bytes.
    const GZIP_4K: &[u8] = &[
        31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 237, 193, 1, 13, 0, 0, 0, 194, 160, 172, 239, 95, 194,
        30, 14, 40, 0, 0, 0, 224, 221, 0, 115, 220, 153, 156, 0, 16, 0, 0,
    ];

    /// Serves one response on a local port: plain HTTP, so the test client allows it.
    async fn serve(head: &'static str, body: &'static [u8]) -> Url {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            let _ = socket.read(&mut request).await;
            let head = format!(
                "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(body).await.unwrap();
        });
        Url::parse(&format!("http://127.0.0.1:{port}/file.json")).unwrap()
    }

    async fn get(url: Url, limit: usize) -> Result<Response, TransportError> {
        let transport = HttpTransport::build("test", Duration::from_secs(5), false).unwrap();
        let request = Request {
            method: Method::Get,
            url,
            body: None,
            session: None,
        };
        transport.send(request, limit).await
    }

    #[tokio::test]
    async fn returns_a_plain_body_unchanged() {
        let url = serve("HTTP/1.1 200 OK", b"{}").await;
        let response = get(url, 1024).await.unwrap();
        assert_eq!((response.status, response.body), (200, b"{}".to_vec()));
    }

    #[tokio::test]
    async fn decompresses_gzip() {
        let url = serve("HTTP/1.1 200 OK\r\nContent-Encoding: gzip", GZIP_OK).await;
        assert_eq!(
            get(url, 1024).await.unwrap().body,
            br#"{"ok":true}"#.to_vec()
        );
    }

    #[tokio::test]
    async fn counts_the_limit_after_decompression() {
        let url = serve("HTTP/1.1 200 OK\r\nContent-Encoding: gzip", GZIP_4K).await;
        assert_eq!(
            get(url, 1024).await.unwrap_err(),
            TransportError::TooLarge { limit: 1024 }
        );
    }

    #[tokio::test]
    async fn does_not_follow_a_redirect() {
        let url = serve(
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/elsewhere",
            b"",
        )
        .await;
        assert_eq!(get(url, 1024).await.unwrap().status, 302);
    }

    #[tokio::test]
    async fn a_corrupt_gzip_body_fails() {
        let url = serve("HTTP/1.1 200 OK\r\nContent-Encoding: gzip", b"not gzip").await;
        assert!(matches!(
            get(url, 1024).await,
            Err(TransportError::Failed(_))
        ));
    }

    #[test]
    fn a_session_is_the_cookie_s_value_and_is_never_printed() {
        let value = "0123456789abcdef0123456789ABCDEF";
        let session = Session::parse(&format!("{value}\n")).unwrap();
        assert_eq!(session.secret(), value);
        assert_eq!(format!("{session:?}"), "Session(hidden)");
        for bad in ["", "abc", &"g".repeat(32), &format!("{value}; a=b")] {
            assert!(Session::parse(bad).is_none(), "{bad}");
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

    #[tokio::test]
    async fn refuses_plain_http() {
        let transport = HttpTransport::new().unwrap();
        let request = Request {
            method: Method::Get,
            url: Url::parse("http://127.0.0.1:1/file.json").unwrap(),
            body: None,
            session: None,
        };
        assert!(matches!(
            transport.send(request, 1024).await,
            Err(TransportError::Failed(_))
        ));
    }
}
