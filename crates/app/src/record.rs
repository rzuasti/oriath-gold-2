//! `--record`: saves each trade request and response as a test fixture, with sellers' personal data scrubbed.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use og_core::trade::transport::{Method, Request, Response, Transport, TransportError};
use serde_json::{Map, Value, json};

/// Response headers worth keeping in a fixture.
const KEPT_HEADERS: [&str; 3] = ["content-type", "retry-after", "x-rate-limit-"];

/// Keys removed wherever they appear: they name or reach a person.
const REMOVED_KEYS: [&str; 5] = [
    "lastCharacterName",
    "whisper",
    "whisper_token",
    "hideout_token",
    "stash",
];

pub struct Recorder<T> {
    inner: T,
    dir: PathBuf,
    count: Mutex<u32>,
}

impl<T> Recorder<T> {
    pub fn new(inner: T, dir: PathBuf) -> Self {
        Self {
            inner,
            dir,
            count: Mutex::new(0),
        }
    }
}

impl<T: Transport> Transport for Recorder<T> {
    async fn send(&self, request: Request, body_limit: usize) -> Result<Response, TransportError> {
        let recorded_request = json!({
            "method": match request.method { Method::Get => "GET", Method::Post => "POST" },
            "url": request.url.as_str(),
            "body": request.body.as_deref().and_then(|b| serde_json::from_slice::<Value>(b).ok()),
        });
        let response = self.inner.send(request, body_limit).await?;
        let number = {
            let mut count = self.count.lock().unwrap_or_else(|e| e.into_inner());
            *count += 1;
            *count
        };
        let path = self.dir.join(format!("{number:02}.json"));
        let fixture = json!({
            "request": recorded_request,
            "response": {
                "status": response.status,
                "headers": kept_headers(&response.headers),
                "body": scrubbed_body(&response.body),
            },
        });
        let text = serde_json::to_string_pretty(&fixture).expect("JSON values serialize");
        if let Err(error) = og_core::files::write_atomic(&path, text.as_bytes()) {
            tracing::warn!(%error, path = %path.display(), "cannot write the recorded response");
        }
        Ok(response)
    }
}

fn kept_headers(headers: &[(String, String)]) -> Map<String, Value> {
    headers
        .iter()
        .filter(|(name, _)| {
            let name = name.to_ascii_lowercase();
            KEPT_HEADERS.iter().any(|kept| name.starts_with(kept))
        })
        .map(|(name, value)| (name.to_ascii_lowercase(), Value::String(value.clone())))
        .collect()
}

/// The body as JSON with sellers scrubbed; a body that is not JSON is kept as text.
fn scrubbed_body(body: &[u8]) -> Value {
    match serde_json::from_slice::<Value>(body) {
        Ok(mut value) => {
            scrub(&mut value, &mut HashMap::new());
            value
        }
        Err(_) => Value::String(String::from_utf8_lossy(body).into_owned()),
    }
}

/// Replaces account names with `Seller01#0001`, … (the same name gets the same stand-in) and removes
/// [`REMOVED_KEYS`].
fn scrub(value: &mut Value, sellers: &mut HashMap<String, String>) {
    match value {
        Value::Object(map) => {
            for key in REMOVED_KEYS {
                map.remove(key);
            }
            if let Some(Value::Object(account)) = map.get_mut("account")
                && let Some(Value::String(name)) = account.get_mut("name")
            {
                let next = sellers.len() + 1;
                *name = sellers
                    .entry(name.clone())
                    .or_insert_with(|| format!("Seller{next:02}#{next:04}"))
                    .clone();
            }
            for child in map.values_mut() {
                scrub(child, sellers);
            }
        }
        Value::Array(items) => {
            for item in items {
                scrub(item, sellers);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sellers_are_scrubbed() {
        let body = json!({ "result": [
            { "listing": { "account": { "name": "RealName#1234", "lastCharacterName": "Char" },
                           "whisper": "@Char hi", "hideout_token": "t", "stash": { "name": "sell" },
                           "price": { "amount": 1, "currency": "divine" } } },
            { "listing": { "account": { "name": "Other#9" } } },
            { "listing": { "account": { "name": "RealName#1234" } } },
        ]});
        let scrubbed = scrubbed_body(body.to_string().as_bytes()).to_string();
        for gone in [
            "RealName",
            "Other#9",
            "Char",
            "whisper",
            "hideout_token",
            "stash",
        ] {
            assert!(!scrubbed.contains(gone), "{gone} in {scrubbed}");
        }
        assert_eq!(scrubbed.matches("Seller01#0001").count(), 2);
        assert!(scrubbed.contains("Seller02#0002") && scrubbed.contains("divine"));
    }

    #[tokio::test]
    async fn each_request_and_its_scrubbed_answer_become_a_numbered_fixture() {
        use og_core::trade::replay::Replay;

        let dir = tempfile::tempdir().unwrap();
        let listing =
            r#"{"result":[{"listing":{"account":{"name":"RealName#1234"},"whisper":"hi"}}]}"#;
        let site = Replay::default()
            .answer(
                200,
                &[("Set-Cookie", "secret"), ("X-Rate-Limit-Ip", "5:10:60")],
                listing,
            )
            .answer(503, &[], "<html>");
        let recorder = Recorder::new(site, dir.path().to_owned());
        let request = |method, body: Option<&str>| Request {
            method,
            url: "https://www.pathofexile.com/api/trade2/search/Standard"
                .parse()
                .unwrap(),
            body: body.map(|body| body.as_bytes().to_vec()),
            session: None,
        };
        let answered = recorder.send(request(Method::Post, Some(r#"{"query":{}}"#)), 1024);
        // The caller gets the answer as it came.
        assert_eq!(answered.await.unwrap().body, listing.as_bytes());
        recorder
            .send(request(Method::Get, None), 1024)
            .await
            .unwrap();

        let fixture = |name: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(dir.path().join(name)).unwrap()).unwrap()
        };
        let first = fixture("01.json");
        assert_eq!(first["request"]["method"], "POST");
        assert_eq!(first["request"]["body"], json!({ "query": {} }));
        assert_eq!(first["response"]["status"], 200);
        assert_eq!(
            first["response"]["headers"],
            json!({ "x-rate-limit-ip": "5:10:60" })
        );
        let account = &first["response"]["body"]["result"][0]["listing"]["account"];
        assert_eq!(account["name"], "Seller01#0001");
        assert!(!first.to_string().contains("whisper"));
        let second = fixture("02.json");
        assert_eq!(second["request"]["method"], "GET");
        assert!(second["request"]["body"].is_null());
        assert_eq!(second["response"]["body"], "<html>");
    }

    #[test]
    fn only_useful_headers_are_kept() {
        let headers = [
            ("Set-Cookie", "__cf_bm=secret"),
            ("X-Rate-Limit-Ip", "5:10:60"),
            ("Retry-After", "60"),
            ("Content-Type", "application/json"),
        ]
        .map(|(n, v)| (n.to_owned(), v.to_owned()));
        let kept = kept_headers(&headers);
        assert_eq!(
            kept.keys().collect::<Vec<_>>(),
            ["content-type", "retry-after", "x-rate-limit-ip"]
        );
    }
}
