//! Shared by the app's tests: a config, folders that go away, fixtures and a trade site that replays them.

use std::ops::Deref;
use std::sync::Mutex;
use std::time::SystemTime;

use og_core::trade::replay;
use og_core::trade::transport::{Request, Response, Session, Transport, TransportError};

use crate::config::Config;
use crate::dirs::Dirs;
use crate::prices::Loaded;

const RECORDED: &str = "../core/tests/fixtures/trade/recorded";

pub fn config(smart_defaults: bool) -> Config {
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

pub fn session() -> Session {
    Session::parse(&"a1".repeat(16)).unwrap()
}

/// Folders removed when dropped.
pub struct TempDirs {
    dirs: Dirs,
    _root: tempfile::TempDir,
}

impl Deref for TempDirs {
    type Target = Dirs;

    fn deref(&self) -> &Dirs {
        &self.dirs
    }
}

/// Folders with empty, fresh trade lists, so nothing is downloaded.
pub fn dirs() -> TempDirs {
    let root = tempfile::tempdir().unwrap();
    for list in ["trade-items.json", "trade-stats.json"] {
        std::fs::write(root.path().join(list), r#"{"result":[]}"#).unwrap();
    }
    TempDirs {
        dirs: Dirs {
            state: root.path().to_owned(),
            cache: root.path().to_owned(),
        },
        _root: root,
    }
}

/// Item text copied from the game.
pub fn game(name: &str) -> String {
    std::fs::read_to_string(format!("../core/tests/fixtures/game/{name}.txt")).unwrap()
}

pub fn price_file() -> Loaded {
    let body = include_bytes!("../../prices/tests/fixtures/price_file.json");
    Loaded {
        file: og_core::prices::PriceFile::parse(body).unwrap(),
        downloaded: SystemTime::now(),
    }
}

/// The text of a response recorded from the trade site.
pub fn recorded(name: &str) -> String {
    std::fs::read_to_string(format!("{RECORDED}/{name}.json")).unwrap()
}

/// Answers each request with the recorded response whose URL part it contains; the last one repeats.
pub struct Recorded {
    routes: Vec<(&'static str, Vec<Response>)>,
    pub sent: Mutex<Vec<String>>,
}

impl Recorded {
    pub fn new(routes: &[(&'static str, &[&str])]) -> Self {
        let responses = |names: &[&str]| {
            names
                .iter()
                .map(|name| replay::response(&recorded(name)))
                .collect()
        };
        Self {
            routes: routes
                .iter()
                .map(|(part, names)| (*part, responses(names)))
                .collect(),
            sent: Mutex::new(Vec::new()),
        }
    }

    /// Requests sent whose URL contains `part`.
    pub fn count(&self, part: &str) -> usize {
        let sent = self.sent.lock().unwrap();
        sent.iter().filter(|url| url.contains(part)).count()
    }
}

impl Transport for Recorded {
    async fn send(&self, request: Request, _: usize) -> Result<Response, TransportError> {
        let url = request.url.to_string();
        let (part, responses) = self
            .routes
            .iter()
            .find(|(part, _)| url.contains(part))
            .unwrap_or_else(|| panic!("no recorded response for {url}"));
        let seen = self.count(part);
        self.sent.lock().unwrap().push(url);
        Ok(responses[seen.min(responses.len() - 1)].clone())
    }
}
