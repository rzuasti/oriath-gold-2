//! Prices the items of one public stash tab in the background: reads the tab from the trade site, prices what is new,
//! and keeps the prices while the items stay there.
//!
//! These are the only trade requests without a key press (decision 41). They fill a part of the request limits, wait
//! while a price check is open, and stop for longer after each block.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use og_core::item::Rarity;
use og_core::prices::shown;
use og_core::stash::{item_text, priced_by_name, search_every_roll};
use og_core::trade::client::{FETCH_PAGE, TradeError};
use og_core::trade::own::{CATEGORIES, Cells, OwnListing};
use og_core::trade::transport::Transport;
use og_ui::{Mark, MarkKind, StashMarks};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::config::{self, ConfigError, StashConfig, Threshold};
use crate::history::History;
use crate::pricer::{CheckError, Found, Pricer};

/// The tab is read again this often while the game is focused.
const READ_EVERY: Duration = Duration::from_secs(30 * 60);
/// The key reads it again when the last read is this old.
const READ_ON_KEY: Duration = Duration::from_secs(5 * 60);
/// The tab is read a last time this long after the game closes: the trade site may list the last items late.
const READ_AFTER_CLOSE: Duration = Duration::from_secs(2 * 60);
/// Every listing is fetched again this often, to find the items that moved.
const READ_ALL_EVERY: Duration = Duration::from_secs(2 * 60 * 60);
/// The job waits once this many requests, the user's included, went out in [`PACE_WINDOW`] (decision 43).
const PACE: usize = 18;
const PACE_WINDOW: Duration = Duration::from_secs(10 * 60);
const PACE_CHECK: Duration = Duration::from_secs(5);
/// The wait after an error that is not about one item.
const RETRY: Duration = Duration::from_secs(10 * 60);
/// The wait after a block, on top of the site's; doubled for each block within [`BLOCK_MEMORY`] of the last.
const AFTER_BLOCK: Duration = Duration::from_secs(10 * 60);
const BLOCK_MEMORY: Duration = Duration::from_secs(4 * 60 * 60);

/// An item of the tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    id: String,
    indexed: String,
    cells: Cells,
    /// `None` for an item that cannot be read.
    text: Option<String>,
    price: Price,
}

/// In divines, for the whole stack.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Price {
    Waiting,
    /// From the price file; looked up again at each read.
    ByName(f64),
    /// The quick sale price of its search.
    Searched(f64),
    Unknown,
}

/// What is known of the tab; saved, so a restart searches nothing again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Tab {
    league: String,
    account: String,
    name: String,
    /// Newest first.
    items: Vec<Entry>,
    /// Listings that are not in the tab, so they are not fetched at each read.
    elsewhere: BTreeSet<String>,
    /// The names of the tabs those are in.
    other_tabs: BTreeSet<String>,
    /// The account's listings that no search returned.
    unseen: usize,
}

impl Tab {
    /// Takes in fetched listings: `asked` for, and those that came back.
    fn update(&mut self, asked: &[String], listings: Vec<OwnListing>) {
        for id in asked {
            self.elsewhere.insert(id.clone());
        }
        let mut found = Vec::new();
        for listing in listings {
            if listing.tab != self.name {
                self.other_tabs.insert(listing.tab);
                continue;
            }
            self.elsewhere.remove(&listing.id);
            let text = item_text(&listing.item)
                .inspect_err(|error| tracing::info!(%error, "stash item left without a price"))
                .ok();
            let price = self
                .items
                .iter()
                .find(|item| item.id == listing.id && item.text == text)
                .map_or(Price::Waiting, |item| item.price);
            found.push(Entry {
                price: if text.is_some() {
                    price
                } else {
                    Price::Unknown
                },
                id: listing.id,
                indexed: listing.indexed,
                cells: listing.cells,
                text,
            });
        }
        // An item asked for that did not come back is sold, priced or in another tab.
        self.items.retain(|item| !asked.contains(&item.id));
        self.items.extend(found);
        self.items.sort_by(|a, b| b.indexed.cmp(&a.indexed));
    }

    /// Forgets what is not among the account's listings; for searches that returned all of them.
    fn keep_only(&mut self, listed: &BTreeSet<String>) {
        self.items.retain(|item| listed.contains(&item.id));
        self.elsewhere.retain(|id| listed.contains(id));
    }

    fn set_price(&mut self, id: &str, price: Price) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.price = price;
        }
    }
}

/// Reads and prices the tab. Shares the pricer with the user's price checks.
pub struct Stash<T> {
    pricer: std::rc::Rc<Pricer<T>>,
    config: StashConfig,
    trash_below: Threshold,
    path: PathBuf,
    history: History,
    tab: RefCell<Tab>,
    /// What the job is doing, when it is not pricing.
    note: RefCell<Option<String>>,
    focused: Cell<bool>,
    asked: Cell<bool>,
    /// When the game closed, until the last read after it.
    closed_at: Cell<Option<Instant>>,
    /// A price check is open.
    paused: Cell<bool>,
    read_at: Cell<Option<Instant>>,
    read_all_at: Cell<Option<Instant>>,
    blocks: Cell<Option<(u32, Instant)>>,
    changed: Notify,
}

impl<T: Transport> Stash<T> {
    /// Starts from the prices saved in `state` for the same league, account and tab.
    pub fn new(
        pricer: std::rc::Rc<Pricer<T>>,
        config: StashConfig,
        state: PathBuf,
    ) -> Result<Self, ConfigError> {
        let path = state.join("stash.json");
        let empty = Tab {
            league: pricer.league().to_owned(),
            account: config.account.clone(),
            name: config.tab.clone(),
            ..Tab::default()
        };
        let saved = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Tab>(&bytes).ok())
            .filter(|saved| {
                (&saved.league, &saved.account, &saved.name)
                    == (&empty.league, &empty.account, &empty.name)
            });
        Ok(Self {
            trash_below: config.trash_below()?,
            pricer,
            config,
            path,
            history: History::of_stash(state),
            tab: RefCell::new(saved.unwrap_or(empty)),
            note: RefCell::new(None),
            focused: Cell::new(false),
            asked: Cell::new(false),
            closed_at: Cell::new(None),
            paused: Cell::new(false),
            read_at: Cell::new(None),
            read_all_at: Cell::new(None),
            blocks: Cell::new(None),
            changed: Notify::new(),
        })
    }

    pub fn set_focused(&self, focused: bool) {
        self.focused.set(focused);
        self.changed.notify_waiters();
    }

    /// The game closed: read the tab a last time, unless it opens again before.
    pub fn set_running(&self, running: bool) {
        self.closed_at.set((!running).then(Instant::now));
        self.changed.notify_waiters();
    }

    /// Holds requests back while a price check is open.
    pub fn set_paused(&self, paused: bool) {
        self.paused.set(paused);
        self.changed.notify_waiters();
    }

    /// The user looks at the tab: read it again unless that just happened.
    pub fn ask(&self) {
        self.asked.set(true);
        self.changed.notify_waiters();
    }

    /// Reads and prices for as long as the daemon runs; `publish` is called after each change.
    pub async fn run(&self, publish: impl Fn(StashMarks)) {
        publish(self.marks());
        loop {
            let wait = match self.round(&publish).await {
                Ok(()) => {
                    self.note.replace(None);
                    None
                }
                Err(error) => {
                    tracing::warn!(%error, "stash pricing stopped for a while");
                    let wait = self.wait_after(&error);
                    self.note.replace(Some(format!(
                        "{error}. Trying again in {} min",
                        wait.as_secs().div_ceil(60)
                    )));
                    Some(wait)
                }
            };
            publish(self.marks());
            match wait {
                Some(wait) => tokio::time::sleep(wait).await,
                None => {
                    let changed = self.changed.notified();
                    if !self.due() {
                        let _ = tokio::time::timeout(self.until_due(), changed).await;
                    }
                }
            }
        }
    }

    /// One read when it is due, and a price for every item that waits for one.
    async fn round(&self, publish: &impl Fn(StashMarks)) -> Result<(), CheckError> {
        loop {
            if self.due() {
                self.read(publish).await?;
            }
            let Some((id, text)) = self.next() else {
                return Ok(());
            };
            let price = self.price(&text).await?;
            self.tab.borrow_mut().set_price(&id, price);
            self.save();
            publish(self.marks());
        }
    }

    fn until_due(&self) -> Duration {
        let since = |at: Option<Instant>, every: Duration| {
            at.map_or(Duration::ZERO, |at| every.saturating_sub(at.elapsed()))
        };
        let on_key = self
            .asked
            .get()
            .then(|| since(self.read_at.get(), READ_ON_KEY));
        let in_game = self
            .focused
            .get()
            .then(|| since(self.read_at.get(), READ_EVERY));
        [on_key, in_game, self.until_last_read()]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(Duration::MAX)
    }

    /// The time left until the read after the game closed, when there is one to come.
    fn until_last_read(&self) -> Option<Duration> {
        let closed_at = self.closed_at.get()?;
        Some(READ_AFTER_CLOSE.saturating_sub(closed_at.elapsed()))
    }

    fn due(&self) -> bool {
        self.until_due().is_zero()
    }

    /// The newest item without a price.
    fn next(&self) -> Option<(String, String)> {
        // Without the orb rates no listing can be valued.
        self.pricer.orb_rates()?;
        let tab = self.tab.borrow();
        let item = tab.items.iter().find(|i| i.price == Price::Waiting)?;
        Some((item.id.clone(), item.text.clone()?))
    }

    /// Reads the tab: searches the account's listings, then fetches those not known yet.
    pub async fn read(&self, publish: &impl Fn(StashMarks)) -> Result<(), CheckError> {
        // A read under way when the game closes is not the last one.
        let is_last = self.until_last_read().is_some_and(|left| left.is_zero());
        self.note.replace(Some("Reading the tab…".to_owned()));
        publish(self.marks());
        let (query_id, ids, total) = self.search_tab().await?;
        let listed: BTreeSet<String> = ids.iter().cloned().collect();
        let complete = listed.len() >= total;
        let all = self
            .read_all_at
            .get()
            .is_none_or(|at| at.elapsed() >= READ_ALL_EVERY);

        let mut wanted = Vec::new();
        {
            let mut tab = self.tab.borrow_mut();
            tab.unseen = total.saturating_sub(listed.len());
            if complete {
                tab.keep_only(&listed);
            }
            if all {
                tab.other_tabs.clear();
            }
            let known: BTreeSet<&str> = tab.items.iter().map(|i| i.id.as_str()).collect();
            let mut seen = BTreeSet::new();
            for id in &ids {
                let is_known = known.contains(id.as_str()) || tab.elsewhere.contains(id);
                if seen.insert(id) && (all || !is_known) {
                    wanted.push(id.clone());
                }
            }
            // Items the searches did not reach: only their listing says whether they are still there.
            let unreached = tab.items.iter().filter(|i| !listed.contains(&i.id));
            wanted.extend(unreached.map(|i| i.id.clone()));
        }
        for page in wanted.chunks(FETCH_PAGE) {
            let listings = self
                .patiently(async || self.pricer.fetch_own(&query_id, page).await)
                .await?;
            self.tab.borrow_mut().update(page, listings);
            self.price_by_name();
            publish(self.marks());
        }
        self.price_by_name();
        self.read_at.set(Some(Instant::now()));
        self.asked.set(false);
        if is_last {
            self.closed_at.set(None);
        }
        if all {
            self.read_all_at.set(Some(Instant::now()));
        }
        self.note.replace(None);
        self.save();
        publish(self.marks());
        Ok(())
    }

    /// The account's listings: a query id, their ids and how many there are. A search returns only some of them, and
    /// listings of the same time in any order, so more searches follow until all are found: the oldest, then by kind.
    async fn search_tab(&self) -> Result<(String, Vec<String>, usize), CheckError> {
        let mut ids: Vec<String> = Vec::new();
        let mut first: Option<(String, usize)> = None;
        for category in std::iter::once(None).chain(CATEGORIES.map(Some)) {
            for oldest_first in [false, true] {
                let found = self
                    .patiently(async || {
                        self.pricer
                            .own_listings(&self.config.account, category, oldest_first)
                            .await
                    })
                    .await;
                let found = match found {
                    Ok(found) => found,
                    // The rest still stands without this kind.
                    Err(CheckError::Trade(TradeError::Site { status: 400, .. }))
                        if category.is_some() =>
                    {
                        tracing::warn!(?category, "the trade site knows no such kind");
                        break;
                    }
                    Err(error) => return Err(error),
                };
                let returned = found.result.len();
                for id in found.result {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                let (_, total) = first.get_or_insert((found.id, found.total as usize));
                if ids.len() >= *total || returned >= found.total as usize {
                    break;
                }
            }
            if first.as_ref().is_some_and(|(_, total)| ids.len() >= *total) {
                break;
            }
        }
        let (query_id, total) = first.expect("the first search was answered");
        Ok((query_id, ids, total))
    }

    /// Sends a request once no price check is open, and our pace and our share of the limits allow it.
    async fn patiently<R>(
        &self,
        request: impl AsyncFn() -> Result<R, CheckError>,
    ) -> Result<R, CheckError> {
        loop {
            loop {
                let changed = self.changed.notified();
                if self.paused.get() {
                    changed.await;
                } else if self.pricer.sent_within(PACE_WINDOW) >= PACE {
                    tokio::time::sleep(PACE_CHECK).await;
                } else {
                    break;
                }
            }
            match request().await {
                Err(CheckError::Trade(TradeError::RateLimited {
                    until,
                    by_site: false,
                })) => {
                    let wait = until.duration_since(SystemTime::now()).unwrap_or_default();
                    // At least a moment: the limiter's clock and ours may differ a little.
                    tokio::time::sleep(wait.max(Duration::from_millis(100))).await;
                }
                answer => return answer,
            }
        }
    }

    /// Prices what the price file knows by name; no request.
    fn price_by_name(&self) {
        let mut tab = self.tab.borrow_mut();
        for item in &mut tab.items {
            if !matches!(item.price, Price::Waiting | Price::ByName(_)) {
                continue;
            }
            let Some(text) = &item.text else { continue };
            match self.pricer.check(text) {
                Ok(checked) if priced_by_name(checked.item.category, checked.item.rarity) => {
                    if let Some(reference) = checked.reference {
                        let count = f64::from(checked.item.stack.unwrap_or(1));
                        item.price = Price::ByName(reference.divines * count);
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::info!(%error, "stash item left without a price");
                    item.price = Price::Unknown;
                }
            }
        }
    }

    /// Prices one item with a search. Errors are those that concern every item.
    async fn price(&self, text: &str) -> Result<Price, CheckError> {
        let checked = self.pricer.check(text)?;
        let preset = checked.presets.active();
        let mut stats = preset.stats.clone();
        if checked.item.rarity == Some(Rarity::Unique) {
            search_every_roll(&mut stats);
        }
        if self.pricer.trades_in_bulk(text, &stats)? {
            return Ok(Price::Unknown);
        }
        let found = self
            .patiently(async || {
                self.pricer
                    .search_in_background(text, &preset.item, &stats)
                    .await
            })
            .await;
        self.history.checked(
            text,
            self.pricer.league(),
            self.pricer.orb_rates(),
            Ok(&checked),
        );
        self.history.searched(&preset.item, &stats, found.as_ref());
        match found {
            Ok(Found::Search {
                quick_sale: Some(price),
                ..
            }) => Ok(Price::Searched(price)),
            Ok(_) | Err(CheckError::Query(_)) => Ok(Price::Unknown),
            // The site does not take this item's search.
            Err(CheckError::Trade(TradeError::Site { status: 400, .. })) => Ok(Price::Unknown),
            Err(error) => Err(error),
        }
    }

    /// How long to send nothing after an error.
    fn wait_after(&self, error: &CheckError) -> Duration {
        let CheckError::Trade(TradeError::RateLimited { until, .. }) = error else {
            return RETRY;
        };
        let count = match self.blocks.get() {
            Some((count, at)) if at.elapsed() < BLOCK_MEMORY => count + 1,
            _ => 1,
        };
        self.blocks.set(Some((count, Instant::now())));
        let left = until.duration_since(SystemTime::now()).unwrap_or_default();
        left + AFTER_BLOCK * 2_u32.pow((count - 1).min(4))
    }

    fn save(&self) {
        let tab = serde_json::to_vec(&*self.tab.borrow()).expect("the tab serializes");
        if let Err(error) = config::write_atomic(&self.path, &tab) {
            tracing::warn!(%error, "cannot save the stash prices");
        }
    }

    /// The marks to draw over the tab.
    pub fn marks(&self) -> StashMarks {
        let tab = self.tab.borrow();
        let rates = self.pricer.orb_rates();
        let kind = |price: Price| match (price, rates) {
            (Price::Waiting, _) => MarkKind::Waiting,
            (Price::ByName(divines) | Price::Searched(divines), Some(rates)) => {
                if self.trash_below.is_met_by(divines, rates) {
                    MarkKind::Priced(shown(divines, rates).text())
                } else {
                    MarkKind::Trash
                }
            }
            _ => MarkKind::NoPrice,
        };
        let mut marks = StashMarks {
            side: if self.config.quad { 24 } else { 12 },
            marks: tab
                .items
                .iter()
                .map(|item| Mark {
                    cells: item.cells,
                    kind: kind(item.price),
                })
                .collect(),
            status: String::new(),
        };
        marks.status = self.status(&tab, &marks, rates.is_some());
        marks
    }

    fn status(&self, tab: &Tab, marks: &StashMarks, has_rates: bool) -> String {
        if let Some(note) = &*self.note.borrow() {
            return note.clone();
        }
        if !has_rates {
            return "No price file: set price_service in the config".to_owned();
        }
        if self.read_at.get().is_none() && marks.marks.is_empty() {
            return "Not read yet".to_owned();
        }
        if marks.marks.is_empty() {
            let mut text = format!("No unpriced items in public tab \"{}\"", tab.name);
            if !tab.other_tabs.is_empty() {
                let tabs: Vec<&str> = tab.other_tabs.iter().map(String::as_str).collect();
                text += &format!("; yours are in: {}", tabs.join(", "));
            }
            return text;
        }
        let mut text = format!("Priced {} of {}", marks.done(), marks.marks.len());
        if tab.unseen > 0 {
            text += &format!(" · {} listings not found", tab.unseen);
        }
        text
    }

    /// The tab for `stash --json`.
    pub fn to_json(&self) -> serde_json::Value {
        let tab = self.tab.borrow();
        serde_json::json!({
            "status": self.marks().status,
            "tab": tab.name,
            "other_tabs": tab.other_tabs,
            "items": tab.items,
        })
    }
}

#[cfg(test)]
#[path = "stash_tests.rs"]
mod tests;
