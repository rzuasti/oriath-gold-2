//! Prices the items of one public stash tab in the background: reads the tab from the trade site, prices what is new,
//! and keeps the prices while the items stay there.
//!
//! These are the only trade requests without a key press (decision 41). They fill a part of the request limits, wait
//! while a price check is open, and stop for longer after each block.

mod schedule;
mod tab;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use og_core::files::write_atomic;
use og_core::prices::shown;
use og_core::stash::priced_by_name;
use og_core::trade::client::{FETCH_PAGE, TradeError};
use og_core::trade::own::CATEGORIES;
use og_core::trade::transport::{Transport, TransportError};
use og_ui::{Mark, MarkKind, StashMarks};
use schedule::Schedule;
use tab::{Entry, Price, Tab};
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::config::StashConfig;
use crate::history::History;
use crate::pricer::{CheckError, Found, Mode, Pricer};

/// The job waits once this many requests, the user's included, went out in [`PACE_WINDOW`] (decision 43).
const PACE: usize = 18;
const PACE_WINDOW: Duration = Duration::from_secs(10 * 60);
// The limiter forgets older requests.
const _: () = assert!(PACE_WINDOW.as_secs() <= og_core::trade::limiter::REMEMBERED.as_secs());
const PACE_CHECK: Duration = Duration::from_secs(5);
/// The job waits this long for each request it sent, so they are spread over the window (decision 49).
const SPACING: Duration = Duration::from_secs(PACE_WINDOW.as_secs() / PACE as u64);
const SIGN_IN: &str = "Sign-in needed: press the key again to open the login";
const RATE_LIMITED: &str = "Rate limited by the trade site";
/// The wait after an error that is not a block.
const RETRY: Duration = Duration::from_secs(10 * 60);
/// An item is skipped after this many errors of its own.
const MAX_FAILURES: u32 = 3;
/// The wait after a block, on top of the site's; doubled for each block within [`BLOCK_MEMORY`] of the last.
const AFTER_BLOCK: Duration = Duration::from_secs(10 * 60);
const BLOCK_MEMORY: Duration = Duration::from_secs(4 * 60 * 60);

/// Reads and prices the tab. Shares the pricer with the user's price checks.
pub struct Stash<T> {
    pricer: Rc<Pricer<T>>,
    config: StashConfig,
    path: PathBuf,
    history: History,
    tab: RefCell<Tab>,
    /// Errors by item text. Not saved: a restart tries skipped items again.
    failures: RefCell<BTreeMap<String, u32>>,
    /// The last read was refused for want of a session.
    sign_in_needed: Cell<bool>,
    /// What the job is doing, when it is not pricing.
    note: RefCell<Option<String>>,
    /// When the job tries again after an error.
    retry_at: Cell<Option<Instant>>,
    schedule: Schedule,
    /// A price check is open.
    paused: Cell<bool>,
    /// When our spacing allows the next request.
    next_at: Cell<Instant>,
    /// Blocks by the site in a row, and when the last one was.
    blocks: Cell<Option<(u32, Instant)>>,
    changed: Notify,
}

impl<T: Transport> Stash<T> {
    /// Starts from the prices saved in `state` for the same league, account and tab.
    pub fn new(pricer: Rc<Pricer<T>>, config: StashConfig, state: PathBuf) -> Self {
        let path = state.join("stash.json");
        let empty = Tab {
            league: pricer.league().to_owned(),
            account: config.account.clone(),
            name: config.tab.clone(),
            ..Tab::default()
        };
        let saved = std::fs::read(&path)
            .ok()
            .and_then(|bytes| {
                serde_json::from_slice::<Tab>(&bytes)
                    .inspect_err(|error| {
                        tracing::warn!(%error, "saved stash prices unreadable; pricing the tab again");
                    })
                    .ok()
            })
            .filter(|saved| {
                (&saved.league, &saved.account, &saved.name)
                    == (&empty.league, &empty.account, &empty.name)
            });
        let tab = saved.unwrap_or(empty);
        Self {
            pricer,
            config,
            path,
            history: History::of_stash(state),
            schedule: Schedule::new(tab.since_read_all(SystemTime::now())),
            tab: RefCell::new(tab),
            failures: RefCell::new(BTreeMap::new()),
            sign_in_needed: Cell::new(false),
            note: RefCell::new(None),
            retry_at: Cell::new(None),
            paused: Cell::new(false),
            next_at: Cell::new(Instant::now()),
            blocks: Cell::new(None),
            changed: Notify::new(),
        }
    }

    pub fn set_focused(&self, focused: bool) {
        self.schedule.set_focused(focused);
        self.changed.notify_waiters();
    }

    /// The game closed: read the tab a last time, unless it opens again before.
    pub fn set_running(&self, running: bool) {
        self.schedule.set_running(running);
        self.changed.notify_waiters();
    }

    /// Holds requests back while a price check is open.
    pub fn set_paused(&self, paused: bool) {
        self.paused.set(paused);
        self.changed.notify_waiters();
    }

    /// The user looks at the tab: read it again unless that just happened.
    pub fn ask(&self) {
        self.schedule.ask();
        self.changed.notify_waiters();
    }

    /// The user signed in: try again.
    pub fn signed_in(&self) {
        self.changed.notify_waiters();
    }

    /// Reads and prices for as long as the daemon runs; `publish` is called after each change.
    pub async fn run(&self, publish: impl Fn(StashMarks)) {
        publish(self.marks());
        loop {
            let result = self.round(&publish).await;
            match result {
                Ok(()) => {
                    publish(self.marks());
                    let changed = self.changed.notified();
                    if !self.schedule.due() {
                        let _ = tokio::time::timeout(self.schedule.until_due(), changed).await;
                    }
                }
                Err(CheckError::Trade(TradeError::SignInNeeded)) => {
                    tracing::info!("stash pricing waits for a sign-in");
                    self.sign_in_needed.set(true);
                    self.note.replace(Some(SIGN_IN.to_owned()));
                    publish(self.marks());
                    // Trying again costs no request without a session.
                    self.changed.notified().await;
                    self.note.take();
                }
                Err(error) => {
                    tracing::warn!(%error, "stash pricing stopped for a while");
                    let retry_at = Instant::now() + self.wait_after(&error);
                    self.note.replace(Some(match error {
                        CheckError::Trade(TradeError::RateLimited { .. }) => {
                            RATE_LIMITED.to_owned()
                        }
                        error => error.to_string(),
                    }));
                    self.retry_at.set(Some(retry_at));
                    while Instant::now() < retry_at {
                        publish(self.marks());
                        let minute = Instant::now() + Duration::from_secs(60);
                        tokio::time::sleep_until(retry_at.min(minute)).await;
                    }
                    self.retry_at.set(None);
                    self.note.take();
                    publish(self.marks());
                }
            }
        }
    }

    /// One read when it is due, and a price for every item that waits for one.
    async fn round(&self, publish: &impl Fn(StashMarks)) -> Result<(), CheckError> {
        loop {
            if self.schedule.due() {
                self.read(publish).await?;
            }
            let Some((id, text)) = self.next() else {
                return Ok(());
            };
            let price = match self.price(&text).await {
                Ok(price) => price,
                Err(error) => {
                    if may_be_the_item(&error) && self.failed(&text) {
                        tracing::warn!(%error, id, "stash item skipped until a restart");
                        publish(self.marks());
                        continue;
                    }
                    return Err(error);
                }
            };
            self.tab.borrow_mut().set_price(&id, price);
            self.save();
            publish(self.marks());
        }
    }

    /// The newest item without a price; those that failed come last.
    fn next(&self) -> Option<(String, String)> {
        // Without the orb rates no listing can be valued.
        self.pricer.orb_rates()?;
        let tab = self.tab.borrow();
        let (_, id, text) = tab
            .items
            .iter()
            .filter(|item| item.price == Price::Waiting)
            .filter_map(|item| {
                let text = item.text.as_deref()?;
                Some((self.failures_of(text), &item.id, text))
            })
            .filter(|(failures, ..)| *failures < MAX_FAILURES)
            .min_by_key(|(failures, ..)| *failures)?;
        Some((id.clone(), text.to_owned()))
    }

    fn failures_of(&self, text: &str) -> u32 {
        self.failures.borrow().get(text).copied().unwrap_or(0)
    }

    /// Counts an error of the item; whether it is skipped from now on.
    fn failed(&self, text: &str) -> bool {
        let mut failures = self.failures.borrow_mut();
        let count = failures.entry(text.to_owned()).or_default();
        *count += 1;
        *count >= MAX_FAILURES
    }

    /// Reads the tab: searches the account's listings, then fetches those not known yet.
    pub async fn read(&self, publish: &impl Fn(StashMarks)) -> Result<(), CheckError> {
        let read = self.schedule.begin();
        self.note.replace(Some("Reading the tab…".to_owned()));
        publish(self.marks());
        let (query_id, ids, total) = self.search_tab().await?;
        let listed: BTreeSet<String> = ids.iter().cloned().collect();
        let complete = listed.len() >= total;
        let all = read.all;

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
            self.price_by_name(false);
            publish(self.marks());
        }
        self.price_by_name(true);
        self.sign_in_needed.set(false);
        self.schedule.finish(read);
        if read.all {
            self.tab.borrow_mut().read_all(SystemTime::now());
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
                } else if Instant::now() < self.next_at.get() {
                    tokio::time::sleep_until(self.next_at.get()).await;
                } else if self.pricer.sent_within(PACE_WINDOW) >= PACE {
                    tokio::time::sleep(PACE_CHECK).await;
                } else {
                    break;
                }
            }
            let started = Instant::now();
            let answer = request().await;
            // One call may send several: a search and its pages. The moment more includes one sent right at the start.
            let sent = self
                .pricer
                .sent_within(started.elapsed() + Duration::from_millis(1));
            self.next_at.set(Instant::now() + SPACING * sent as u32);
            match answer {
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

    /// Prices what the price file knows by name; no request. `again` looks up the items priced so before too: the
    /// file may have changed.
    fn price_by_name(&self, again: bool) {
        let mut tab = self.tab.borrow_mut();
        for item in &mut tab.items {
            let wanted = match item.price {
                Price::Waiting => true,
                Price::ByName(_) => again,
                Price::Searched(_) | Price::Unknown => false,
            };
            if !wanted {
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

    /// Prices one item with a search.
    async fn price(&self, text: &str) -> Result<Price, CheckError> {
        let (checked, Some(stats)) = self.pricer.check_to_sell(text)? else {
            return Ok(Price::Unknown);
        };
        let preset = checked.presets.active();
        let search = async || {
            let mode = Mode::Background;
            self.pricer.search(text, &preset.item, &stats, mode).await
        };
        let found = self.patiently(search).await;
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
        if let Err(error) = write_atomic(&self.path, &tab) {
            tracing::warn!(%error, "cannot save the stash prices");
        }
    }

    /// The marks to draw over the tab.
    pub fn marks(&self) -> StashMarks {
        let tab = self.tab.borrow();
        let rates = self.pricer.orb_rates();
        let skipped = |item: &Entry| {
            let text = item.text.as_deref();
            text.is_some_and(|text| self.failures_of(text) >= MAX_FAILURES)
        };
        let kind = |item: &Entry| match (item.price, rates) {
            (Price::Waiting, _) if skipped(item) => MarkKind::NoPrice,
            (Price::Waiting, _) => MarkKind::Waiting,
            (Price::ByName(divines) | Price::Searched(divines), Some(rates)) => {
                if self.config.trash_below.is_met_by(divines, rates) {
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
                    kind: kind(item),
                })
                .collect(),
            status: String::new(),
            sign_in: self.sign_in_needed.get(),
        };
        marks.status = self.status(&tab, &marks, rates.is_some());
        marks
    }

    fn status(&self, tab: &Tab, marks: &StashMarks, has_rates: bool) -> String {
        if let Some(note) = &*self.note.borrow() {
            let Some(retry_at) = self.retry_at.get() else {
                return note.clone();
            };
            let left = retry_at.saturating_duration_since(Instant::now());
            let minutes = left.as_secs_f64() / 60.0;
            return format!("{note}. Trying again in {} min", minutes.ceil());
        }
        if !has_rates {
            return "No price file: set price_service in the config".to_owned();
        }
        if self.schedule.never_read() && marks.marks.is_empty() {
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

/// Whether the item's own search may have caused the error, rather than the site or the connection.
fn may_be_the_item(error: &CheckError) -> bool {
    match error {
        CheckError::Parse(_) | CheckError::Query(_) => true,
        CheckError::Trade(error) => matches!(
            error,
            TradeError::Site { .. }
                | TradeError::UnexpectedStatus { .. }
                | TradeError::BadId
                | TradeError::BadResponse(_)
                | TradeError::Transport(TransportError::TooLarge { .. })
        ),
        CheckError::Config(_) | CheckError::Read(_) | CheckError::Data(_) => false,
    }
}

#[cfg(test)]
mod tests;
