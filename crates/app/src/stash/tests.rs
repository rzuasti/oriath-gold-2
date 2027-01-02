//! Tests of the stash job, against a made-up trade site.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Mutex;

use og_core::trade::transport::{Request, Response, TransportError};
use serde_json::{Value, json};

use super::schedule::{READ_AFTER_CLOSE, READ_EVERY, READ_ON_KEY};
use super::*;
use crate::config::Threshold;
use crate::dirs::Dirs;
use crate::session::SessionFile;
use crate::test_support::{self, TempDirs, config, dirs, price_file, session};

/// A trade site with one account's listings, whose every other search finds the recorded helmets.
#[derive(Default)]
struct Site {
    /// Newest first: id and listing.
    own: Mutex<Vec<(String, Value)>>,
    /// The most ids a search returns.
    page: usize,
    blocked: Mutex<bool>,
    /// The site takes the session for expired.
    expired: Mutex<bool>,
    /// A search whose query has this text gets an id that cannot be used.
    bad_search: Option<&'static str>,
    /// `own asc`, `own desc`, `fetch 3`, `search`, `page`.
    sent: Mutex<Vec<String>>,
    searches: Mutex<Vec<Value>>,
}

impl Site {
    fn new(own: Vec<(String, Value)>) -> Self {
        Self {
            own: Mutex::new(own),
            page: 50,
            ..Self::default()
        }
    }

    fn sent(&self) -> Vec<String> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }

    fn answer(&self, request: &Request) -> (String, Value) {
        let path = request.url.path().to_owned();
        if path.contains("data/leagues") {
            return ("leagues".into(), recorded("leagues"));
        }
        let own = self.own.lock().unwrap();
        if let Some(ids) = path.split("/fetch/").nth(1) {
            if !ids.contains("own") {
                return ("page".into(), recorded("fetch-rare-helmet-1"));
            }
            let ids: Vec<&str> = ids.split(',').collect();
            let listings: BTreeMap<&str, &Value> =
                own.iter().map(|(id, l)| (id.as_str(), l)).collect();
            let result: Vec<_> = ids.iter().map(|id| listings.get(id)).collect();
            return (format!("fetch {}", ids.len()), json!({ "result": result }));
        }
        let body: Value = serde_json::from_slice(request.body.as_ref().unwrap()).unwrap();
        if !body.to_string().contains("unpriced") {
            let mut found = recorded("search-rare-helmet-filters");
            let bad = self
                .bad_search
                .is_some_and(|t| body.to_string().contains(t));
            self.searches.lock().unwrap().push(body);
            if bad {
                found["id"] = json!("bad id");
                return ("bad search".into(), found);
            }
            return ("search".into(), found);
        }
        if *self.expired.lock().unwrap() {
            return (
                "own refused".into(),
                json!({ "error": { "code": 2, "message": "Query is too complex." } }),
            );
        }
        let order = body["sort"]["indexed"].as_str().unwrap().to_owned();
        let category =
            body["query"]["filters"]["type_filters"]["filters"]["category"]["option"].as_str();
        // The made-up site sorts belts into `accessory` and nothing else anywhere.
        let mut ids: Vec<&String> = own
            .iter()
            .filter(|(_, listing)| match category {
                None => true,
                Some("accessory") => listing["item"]["typeLine"] == "Wide Belt",
                Some(_) => false,
            })
            .map(|(id, _)| id)
            .collect();
        let total = ids.len();
        if order == "asc" {
            ids.reverse();
        }
        ids.truncate(self.page);
        let found = json!({ "id": "query", "total": total, "result": ids });
        let name = category.map_or(String::new(), |c| format!("{c} "));
        (format!("own {name}{order}"), found)
    }
}

impl Transport for Site {
    async fn send(&self, request: Request, _: usize) -> Result<Response, TransportError> {
        let (name, body) = self.answer(&request);
        self.sent.lock().unwrap().push(name);
        let blocked = *self.blocked.lock().unwrap();
        Ok(Response {
            status: if blocked { 429 } else { 200 },
            headers: if blocked {
                vec![("retry-after".into(), "600".into())]
            } else {
                Vec::new()
            },
            body: body.to_string().into_bytes(),
        })
    }
}

/// The body of a response recorded from the trade site.
fn recorded(name: &str) -> Value {
    let recorded: Value = serde_json::from_str(&test_support::recorded(name)).unwrap();
    recorded["response"]["body"].clone()
}

fn listing(number: u32, tab: &str, item: Value) -> (String, Value) {
    let id = format!("own{number}");
    let listing = json!({
        "id": id,
        "listing": {
            "indexed": format!("2026-12-28T10:{:02}:00Z", 59 - number),
            "stash": { "name": tab, "x": number, "y": 0 },
        },
        "item": item,
    });
    (id, listing)
}

fn saved_item(index: usize) -> Value {
    let body = include_str!("../../../core/tests/fixtures/trade/fetch.json");
    serde_json::from_str::<Value>(body).unwrap()["result"][index]["item"].clone()
}

fn rare() -> Value {
    saved_item(9)
}

fn unique() -> Value {
    saved_item(10)
}

fn orbs(count: u32) -> Value {
    json!({
        "baseType": "Orb of Alchemy", "typeLine": "Orb of Alchemy", "name": "",
        "frameType": 5, "stackSize": count, "w": 1, "h": 1, "ilvl": 0,
        "properties": [{ "name": "Stack Size", "values": [[format!("{count}/20"), 0]], "type": 32 }],
    })
}

fn settings() -> StashConfig {
    StashConfig {
        account: "Name#1234".into(),
        tab: "loot".into(),
        quad: true,
        folder: false,
        trash_below: threshold("1 c"),
    }
}

fn threshold(text: &str) -> Threshold {
    Threshold::try_from(text.to_owned()).unwrap()
}

/// The stash job over `site`, with the folders it writes to.
async fn stash(site: &Site) -> (TempDirs, Stash<&Site>) {
    let dirs = dirs();
    let stash = reopened(site, &dirs, settings()).await;
    (dirs, stash)
}

async fn reopened<'a>(site: &'a Site, dirs: &Dirs, settings: StashConfig) -> Stash<&'a Site> {
    SessionFile::new(&dirs.state).save(&session()).unwrap();
    let pricer = Pricer::new(site, &config(true), Some(price_file()), dirs)
        .await
        .unwrap();
    Stash::new(Rc::new(pricer), settings, dirs.state.clone())
}

fn kinds(marks: &StashMarks) -> Vec<MarkKind> {
    marks.marks.iter().map(|mark| mark.kind.clone()).collect()
}

#[tokio::test(start_paused = true)]
async fn prices_the_items_of_the_tab_and_keeps_the_prices() {
    let site = Site::new(vec![
        listing(1, "loot", orbs(20)),
        listing(2, "loot", rare()),
        listing(3, "other", rare()),
    ]);
    let dirs = dirs();
    let stash = reopened(&site, &dirs, settings()).await;
    stash.set_focused(true);
    let published = RefCell::new(Vec::new());
    stash
        .round(&|marks| published.borrow_mut().push(marks))
        .await
        .unwrap();
    assert_eq!(
        site.sent(),
        ["leagues", "own desc", "fetch 3", "search", "page"]
    );
    let marks = stash.marks();
    assert_eq!((marks.side, marks.marks.len()), (24, 2));
    let kinds_now = kinds(&marks);
    // 20 orbs at 0.0028 divines, under one chaos orb.
    assert_eq!(kinds_now[0], MarkKind::Trash);
    assert!(!matches!(
        kinds_now[1],
        MarkKind::Waiting | MarkKind::NoPrice
    ));
    assert_eq!(marks.status, "Priced 2 of 2");
    assert!(
        published
            .borrow()
            .iter()
            .any(|m| m.status == "Priced 1 of 2" || kinds(m).contains(&MarkKind::Waiting)),
        "marks show before every item has its price"
    );
    let log = std::fs::read_to_string(dirs.state.join("stash.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 2, "one check and its search");

    // A new start: read again, nothing fetched or searched again.
    drop(stash);
    let stash = reopened(&site, &dirs, settings()).await;
    assert_eq!(kinds(&stash.marks()), kinds_now);
    stash.set_focused(true);
    stash.round(&|_| {}).await.unwrap();
    assert_eq!(site.sent(), ["leagues", "own desc"]);
    assert_eq!(kinds(&stash.marks()), kinds_now);

    // A start long after: every listing is fetched again, to find the items that moved.
    drop(stash);
    let path = dirs.state.join("stash.json");
    let mut saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(saved["read_all_at"].as_u64().unwrap() > 0);
    saved["read_all_at"] = json!(1);
    std::fs::write(&path, saved.to_string()).unwrap();
    let stash = reopened(&site, &dirs, settings()).await;
    stash.set_focused(true);
    stash.round(&|_| {}).await.unwrap();
    assert_eq!(site.sent(), ["leagues", "own desc", "fetch 3"]);
    assert_eq!(kinds(&stash.marks()), kinds_now);
}

#[tokio::test(start_paused = true)]
async fn a_later_read_fetches_only_what_is_new() {
    let site = Site::new(vec![
        listing(2, "loot", orbs(5)),
        listing(3, "other", rare()),
    ]);
    let (_dirs, stash) = stash(&site).await;
    stash.read(&|_| {}).await.unwrap();
    site.sent();
    {
        let mut own = site.own.lock().unwrap();
        own.remove(0);
        own.insert(0, listing(1, "loot", orbs(7)));
    }
    stash.read(&|_| {}).await.unwrap();
    assert_eq!(site.sent(), ["own desc", "fetch 1"]);
    let marks = stash.marks();
    assert_eq!(marks.marks.len(), 1, "the sold item is gone");
    assert_eq!(marks.marks[0].cells.x, 1);
}

#[tokio::test(start_paused = true)]
async fn searches_the_oldest_too_when_there_are_more_than_a_search_returns() {
    let own = (1..=4).map(|n| listing(n, "loot", orbs(n))).collect();
    let mut site = Site::new(own);
    site.page = 2;
    let (_dirs, stash) = stash(&site).await;
    stash.read(&|_| {}).await.unwrap();
    assert_eq!(site.sent(), ["leagues", "own desc", "own asc", "fetch 4"]);
    assert_eq!(stash.marks().marks.len(), 4);
}

#[tokio::test(start_paused = true)]
async fn searches_by_kind_what_both_searches_miss() {
    let items = [orbs(1), orbs(2), rare(), orbs(3), orbs(4)];
    let own = (1..).zip(items).map(|(n, i)| listing(n, "loot", i));
    let mut site = Site::new(own.collect());
    site.page = 2;
    let (_dirs, stash) = stash(&site).await;
    stash.read(&|_| {}).await.unwrap();
    assert_eq!(
        site.sent()[1..],
        [
            "own desc",
            "own asc",
            "own armour desc",
            "own weapon desc",
            "own accessory desc",
            "fetch 5"
        ]
    );
    assert_eq!(stash.marks().marks.len(), 5);

    // Nothing finds the third orb.
    let own = (1..=5).map(|n| listing(n, "loot", orbs(n)));
    *site.own.lock().unwrap() = own.collect();
    stash.read(&|_| {}).await.unwrap();
    assert!(stash.marks().status.ends_with("1 listings not found"));
}

#[tokio::test(start_paused = true)]
async fn a_unique_is_searched_by_its_rolls() {
    let site = Site::new(vec![listing(1, "loot", unique())]);
    let (_dirs, stash) = stash(&site).await;
    stash.set_focused(true);
    stash.round(&|_| {}).await.unwrap();
    let searches = site.searches.lock().unwrap();
    let filters = searches[0]["query"]["stats"].to_string();
    assert!(filters.contains("\"min\""), "{filters}");
}

#[tokio::test(start_paused = true)]
async fn the_threshold_decides_what_is_trash() {
    let site = Site::new(vec![listing(1, "loot", orbs(20))]);
    for (trash_below, trash) in [("0.01 div", false), ("1 div", true)] {
        let settings = StashConfig {
            trash_below: threshold(trash_below),
            ..settings()
        };
        let dirs = dirs();
        let stash = reopened(&site, &dirs, settings).await;
        stash.read(&|_| {}).await.unwrap();
        assert_eq!(kinds(&stash.marks())[0] == MarkKind::Trash, trash);
    }
}

#[tokio::test(start_paused = true)]
async fn names_the_tabs_that_do_have_items() {
    let site = Site::new(vec![listing(1, "other", rare())]);
    let (_dirs, stash) = stash(&site).await;
    assert_eq!(stash.marks().status, "Not read yet");
    stash.read(&|_| {}).await.unwrap();
    assert_eq!(
        stash.marks().status,
        "No unpriced items in public tab \"loot\"; yours are in: other"
    );
}

#[tokio::test(start_paused = true)]
async fn waits_while_a_price_check_is_open() {
    let site = Site::new(vec![listing(1, "loot", orbs(5))]);
    let (_dirs, stash) = stash(&site).await;
    stash.set_paused(true);
    let read = async { stash.read(&|_| {}).await.unwrap() };
    let resume = async {
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert!(site.sent().is_empty());
        stash.set_paused(false);
    };
    tokio::join!(read, resume);
    assert_eq!(site.sent(), ["leagues", "own desc", "fetch 1"]);
}

#[tokio::test(start_paused = true)]
async fn waits_for_a_sign_in_without_a_request() {
    let site = Site::new(vec![listing(1, "loot", orbs(20))]);
    let (dirs, stash) = stash(&site).await;
    let file = SessionFile::new(&dirs.state);
    *site.expired.lock().unwrap() = true;
    stash.ask();
    let running = stash.run(|_| {});
    let using = async {
        let hour = Duration::from_secs(60 * 60);
        tokio::time::sleep(hour).await;
        // Refused once: the session is gone, and nothing more is sent.
        assert_eq!(site.sent(), ["leagues", "own refused"]);
        assert!(file.load().is_none());
        let marks = stash.marks();
        assert!(marks.sign_in);
        assert_eq!(marks.status, SIGN_IN);
        stash.ask();
        tokio::time::sleep(hour).await;
        assert!(site.sent().is_empty());

        *site.expired.lock().unwrap() = false;
        file.save(&session()).unwrap();
        stash.signed_in();
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert_eq!(site.sent(), ["own desc", "fetch 1"]);
        let marks = stash.marks();
        assert!(!marks.sign_in);
        assert_eq!(marks.status, "Priced 1 of 1");
    };
    tokio::select! {
        () = running => unreachable!("the job runs on"),
        () = using => {}
    }
}

#[tokio::test(start_paused = true)]
async fn an_item_that_keeps_failing_is_skipped_until_a_restart() {
    let site = Site {
        bad_search: Some("Revered Resin"),
        ..Site::new(vec![
            listing(1, "loot", unique()),
            listing(2, "loot", rare()),
        ])
    };
    let dirs = dirs();
    let stash = reopened(&site, &dirs, settings()).await;
    stash.read(&|_| {}).await.unwrap();
    site.sent();

    stash.round(&|_| {}).await.unwrap_err();
    assert_eq!(site.sent(), ["bad search"]);
    // The other item goes first now.
    stash.round(&|_| {}).await.unwrap_err();
    assert_eq!(site.sent(), ["search", "page", "bad search"]);
    assert_eq!(kinds(&stash.marks())[0], MarkKind::Waiting);
    // The last try: skipped, and no error any more.
    stash.round(&|_| {}).await.unwrap();
    assert_eq!(site.sent(), ["bad search"]);
    assert_eq!(kinds(&stash.marks())[0], MarkKind::NoPrice);
    assert_eq!(stash.marks().status, "Priced 2 of 2");
    stash.round(&|_| {}).await.unwrap();
    assert!(site.sent().is_empty());

    let stash = reopened(&site, &dirs, settings()).await;
    assert_eq!(kinds(&stash.marks())[0], MarkKind::Waiting);
    stash.round(&|_| {}).await.unwrap_err();
    assert_eq!(site.sent(), ["leagues", "bad search"]);
}

#[test]
fn errors_of_the_site_or_the_connection_are_not_the_items() {
    let of_item = |error: TradeError| may_be_the_item(&error.into());
    assert!(of_item(TradeError::BadId));
    assert!(of_item(TradeError::UnexpectedStatus { status: 500 }));
    assert!(of_item(TransportError::TooLarge { limit: 1 }.into()));
    assert!(!of_item(TransportError::Failed("no route".into()).into()));
    assert!(!of_item(TradeError::NotJson { status: 503 }));
    assert!(!of_item(TradeError::LeagueNotListed("X".into())));
    assert!(!of_item(TradeError::RateLimited {
        until: SystemTime::now(),
        by_site: true
    }));
}

#[tokio::test(start_paused = true)]
async fn a_block_stops_it_for_longer_each_time() {
    let site = Site::new(vec![listing(1, "loot", orbs(5))]);
    let (_dirs, stash) = stash(&site).await;
    *site.blocked.lock().unwrap() = true;
    let error = stash.read(&|_| {}).await.unwrap_err();
    assert!(matches!(
        error,
        CheckError::Trade(TradeError::RateLimited { by_site: true, .. })
    ));
    assert_eq!(site.sent().len(), 1, "nothing more is sent");
    let first = stash.wait_after(&error);
    let second = stash.wait_after(&error);
    assert!(first > AFTER_BLOCK);
    assert!(second >= first + AFTER_BLOCK - Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn the_status_counts_down_to_the_next_try() {
    let site = Site::new(vec![listing(1, "loot", orbs(5))]);
    let (_dirs, stash) = stash(&site).await;
    *site.blocked.lock().unwrap() = true;
    stash.ask();
    let status = RefCell::new(String::new());
    let minutes = || -> u64 {
        let status = status.borrow();
        let left = status.strip_prefix("Rate limited by the trade site. Trying again in ");
        let left = left.and_then(|left| left.strip_suffix(" min"));
        left.unwrap_or_else(|| panic!("{status}")).parse().unwrap()
    };
    let running = stash.run(|marks| {
        status.replace(marks.status);
    });
    let using = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let first = minutes();
        assert!(first > 10);
        tokio::time::sleep(Duration::from_secs(5 * 60)).await;
        assert_eq!(minutes(), first - 5);
    };
    tokio::select! {
        () = running => unreachable!("the job runs on"),
        () = using => {}
    }
}

#[tokio::test(start_paused = true)]
async fn the_progress_shows_again_once_the_job_goes_on() {
    let site = Site::new(vec![
        listing(1, "loot", unique()),
        listing(2, "loot", rare()),
    ]);
    let (dirs, stash) = stash(&site).await;
    *site.expired.lock().unwrap() = true;
    stash.ask();
    let seen = RefCell::new(Vec::new());
    let running = stash.run(|marks| seen.borrow_mut().push(marks.status));
    let using = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(seen.take().last().unwrap(), SIGN_IN);
        *site.expired.lock().unwrap() = false;
        SessionFile::new(&dirs.state).save(&session()).unwrap();
        stash.signed_in();
        tokio::time::sleep(Duration::from_secs(600)).await;
        assert!(seen.take().contains(&"Priced 1 of 2".to_owned()));
    };
    tokio::select! {
        () = running => unreachable!("the job runs on"),
        () = using => {}
    }
}

#[tokio::test(start_paused = true)]
async fn reads_when_the_game_is_focused_or_the_key_is_pressed() {
    let site = Site::new(Vec::new());
    let (_dirs, stash) = stash(&site).await;
    assert!(!stash.schedule.due());
    stash.set_focused(true);
    assert!(stash.schedule.due());
    stash.read(&|_| {}).await.unwrap();
    assert!(!stash.schedule.due());
    stash.ask();
    assert!(!stash.schedule.due(), "it was just read");
    tokio::time::advance(READ_ON_KEY).await;
    assert!(stash.schedule.due());
    stash.read(&|_| {}).await.unwrap();
    tokio::time::advance(READ_ON_KEY).await;
    assert!(!stash.schedule.due());
    tokio::time::advance(READ_EVERY).await;
    assert!(stash.schedule.due());
}

#[tokio::test(start_paused = true)]
async fn a_steady_stream_of_requests_keeps_the_pace() {
    let site = Site::new(vec![listing(1, "loot", orbs(5))]);
    let (_dirs, stash) = stash(&site).await;
    let start = Instant::now();
    while site.sent.lock().unwrap().len() < PACE {
        stash.read(&|_| {}).await.unwrap();
    }
    assert!(start.elapsed() < PACE_WINDOW);
    stash.read(&|_| {}).await.unwrap();
    assert!(start.elapsed() >= PACE_WINDOW);
}

#[tokio::test(start_paused = true)]
async fn requests_are_spread_out() {
    let site = Site::new(vec![
        listing(1, "loot", unique()),
        listing(2, "loot", rare()),
    ]);
    let (_dirs, stash) = stash(&site).await;
    let start = Instant::now();
    stash.read(&|_| {}).await.unwrap();
    assert!(start.elapsed() >= SPACING, "the fetch waits for the search");
    assert_eq!(site.sent(), ["leagues", "own desc", "fetch 2"]);
    let mut before = 2;
    for _ in 0..2 {
        let (id, item) = stash.next().unwrap();
        let price = stash.price(&item).await.unwrap();
        stash.tab.borrow_mut().set_price(&id, price);
        assert!(start.elapsed() >= SPACING * before);
        let sent = site.sent();
        assert!(sent.len() >= 2, "a search and its page: {sent:?}");
        before += sent.len() as u32;
    }
}

#[tokio::test(start_paused = true)]
async fn reads_once_more_after_the_game_closes() {
    let site = Site::new(Vec::new());
    let (_dirs, stash) = stash(&site).await;
    stash.read(&|_| {}).await.unwrap();
    stash.set_running(false);
    assert!(
        !stash.schedule.due(),
        "the site may not list the last items yet"
    );
    // A read before its time, such as one under way at the close, does not count.
    stash.read(&|_| {}).await.unwrap();
    tokio::time::advance(READ_AFTER_CLOSE).await;
    assert!(stash.schedule.due());
    stash.read(&|_| {}).await.unwrap();
    tokio::time::advance(READ_EVERY * 2).await;
    assert!(!stash.schedule.due(), "only once");
}

#[tokio::test(start_paused = true)]
async fn a_game_that_opens_again_needs_no_last_read() {
    let site = Site::new(Vec::new());
    let (_dirs, stash) = stash(&site).await;
    stash.set_running(false);
    tokio::time::advance(READ_AFTER_CLOSE / 2).await;
    stash.set_running(true);
    tokio::time::advance(READ_AFTER_CLOSE).await;
    assert!(!stash.schedule.due());
}

#[tokio::test(start_paused = true)]
async fn the_running_job_makes_the_last_read_by_itself() {
    let site = Site::new(vec![listing(1, "loot", orbs(5))]);
    let (_dirs, stash) = stash(&site).await;
    let publish = |_: StashMarks| {};
    tokio::select! {
        () = stash.run(publish) => unreachable!("it runs for good"),
        () = async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            assert!(site.sent().is_empty());
            stash.set_running(false);
            tokio::time::sleep(READ_AFTER_CLOSE * 2).await;
        } => {}
    }
    assert_eq!(site.sent(), ["leagues", "own desc", "fetch 1"]);
}

#[tokio::test(start_paused = true)]
async fn the_tab_prints_as_json_without_searching_its_items() {
    let site = Site::new(vec![
        listing(1, "loot", rare()),
        listing(2, "sell", orbs(5)),
    ]);
    let (_dirs, stash) = stash(&site).await;
    stash.read(&|_| {}).await.unwrap();
    let printed = stash.to_json();
    assert_eq!(printed["tab"], "loot");
    assert_eq!(printed["other_tabs"], json!(["sell"]));
    assert!(printed["status"].is_string());
    let items = printed["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert!(items[0]["text"].as_str().unwrap().contains("Rarity: Rare"));
    assert_eq!(items[0]["price"], "waiting");
    assert!(!site.sent().contains(&"search".to_owned()));
}
