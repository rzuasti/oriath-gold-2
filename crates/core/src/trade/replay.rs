//! A transport for tests: answers with queued responses, some recorded from the live site.

use std::collections::VecDeque;
use std::sync::Mutex;

use super::transport::{Request, Response, Transport, TransportError};

/// Answers with queued responses and keeps the requests it got.
#[derive(Default)]
pub struct Replay {
    responses: Mutex<VecDeque<Result<Response, TransportError>>>,
    pub requests: Mutex<Vec<Request>>,
}

impl Replay {
    pub fn answer(self, status: u16, headers: &[(&str, &str)], body: &str) -> Self {
        self.responses.lock().unwrap().push_back(Ok(Response {
            status,
            headers: headers
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
            body: body.as_bytes().to_vec(),
        }));
        self
    }

    pub fn fail(self) -> Self {
        self.responses
            .lock()
            .unwrap()
            .push_back(Err(TransportError::Failed("connection refused".into())));
        self
    }
}

impl Transport for Replay {
    async fn send(&self, request: Request, _: usize) -> Result<Response, TransportError> {
        self.requests.lock().unwrap().push(request);
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("a queued response")
    }
}

/// Queues a response recorded with `oriath-gold check --record`.
pub fn recorded(replay: Replay, fixture: &str) -> Replay {
    let recorded: serde_json::Value = serde_json::from_str(fixture).unwrap();
    let response = &recorded["response"];
    let headers: Vec<(&str, &str)> = response["headers"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str().unwrap()))
        .collect();
    let status = response["status"].as_u64().unwrap() as u16;
    replay.answer(status, &headers, &response["body"].to_string())
}
