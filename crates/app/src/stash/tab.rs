//! What is known of the stash tab: its items, their prices, and the account's listings elsewhere.

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use og_core::stash::item_text;
use og_core::trade::own::{Cells, OwnListing};
use serde::{Deserialize, Serialize};

/// An item of the tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub indexed: String,
    pub cells: Cells,
    /// `None` for an item that cannot be read.
    pub text: Option<String>,
    pub price: Price,
}

/// In divines, for the whole stack.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Price {
    Waiting,
    /// From the price file; looked up again at each read.
    ByName(f64),
    /// The quick sale price of its search.
    Searched(f64),
    Unknown,
}

/// What is known of the tab; saved, so a restart searches nothing again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tab {
    pub league: String,
    pub account: String,
    pub name: String,
    /// Newest first.
    pub items: Vec<Entry>,
    /// Listings that are not in the tab, so they are not fetched at each read.
    pub elsewhere: BTreeSet<String>,
    /// The names of the tabs those are in.
    pub other_tabs: BTreeSet<String>,
    /// The account's listings that no search returned.
    pub unseen: usize,
    /// When every listing was last fetched, in seconds since the Unix epoch.
    pub read_all_at: Option<u64>,
}

impl Tab {
    /// How long ago every listing was fetched; `None` if never, or by a clock that has been set back since.
    pub fn since_read_all(&self, now: SystemTime) -> Option<Duration> {
        let at = UNIX_EPOCH + Duration::from_secs(self.read_all_at?);
        now.duration_since(at).ok()
    }

    /// Every listing was fetched just now.
    pub fn read_all(&mut self, now: SystemTime) {
        let since_epoch = now.duration_since(UNIX_EPOCH).unwrap_or_default();
        self.read_all_at = Some(since_epoch.as_secs());
    }

    /// Takes in fetched listings: `asked` for, and those that came back.
    pub fn update(&mut self, asked: &[String], listings: Vec<OwnListing>) {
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
    pub fn keep_only(&mut self, listed: &BTreeSet<String>) {
        self.items.retain(|item| listed.contains(&item.id));
        self.elsewhere.retain(|id| listed.contains(id));
    }

    pub fn set_price(&mut self, id: &str, price: Price) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.price = price;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn listing(id: &str, tab: &str, minute: u32) -> OwnListing {
        OwnListing {
            id: id.into(),
            indexed: format!("2026-12-28T10:{minute:02}:00Z"),
            tab: tab.into(),
            cells: Cells {
                x: minute,
                y: 0,
                w: 1,
                h: 1,
            },
            // Not an item: it gets no text and no price.
            item: json!({}),
        }
    }

    fn ids(tab: &Tab) -> Vec<&str> {
        tab.items.iter().map(|item| item.id.as_str()).collect()
    }

    fn tab() -> Tab {
        Tab {
            name: "loot".into(),
            ..Tab::default()
        }
    }

    #[test]
    fn listings_of_the_tab_are_kept_newest_first_and_the_others_remembered() {
        let mut tab = tab();
        let asked = ["a", "b", "c", "gone"].map(String::from);
        let found = vec![
            listing("a", "loot", 1),
            listing("b", "sell", 2),
            listing("c", "loot", 3),
        ];
        tab.update(&asked, found);
        assert_eq!(ids(&tab), ["c", "a"]);
        assert_eq!(tab.other_tabs, BTreeSet::from(["sell".to_owned()]));
        // Asked for and not in the tab: not fetched again.
        assert_eq!(
            tab.elsewhere,
            BTreeSet::from(["b".to_owned(), "gone".to_owned()])
        );
        assert!(tab.items.iter().all(|item| item.price == Price::Unknown));
    }

    #[test]
    fn an_item_asked_for_again_that_is_gone_leaves_the_tab() {
        let mut tab = tab();
        tab.update(
            &["a".into(), "c".into()],
            vec![listing("a", "loot", 1), listing("c", "loot", 3)],
        );
        tab.update(&["a".into()], Vec::new());
        assert_eq!(ids(&tab), ["c"]);
        // Listings no search returns any more are forgotten.
        tab.keep_only(&BTreeSet::new());
        assert!(tab.items.is_empty() && tab.elsewhere.is_empty());
    }

    #[test]
    fn the_last_fetch_of_every_listing_is_dated() {
        let mut tab = tab();
        let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(tab.since_read_all(now), None);
        tab.read_all(now);
        let hour = Duration::from_secs(3600);
        assert_eq!(tab.since_read_all(now + hour), Some(hour));
        // A clock set back: as if never.
        assert_eq!(tab.since_read_all(now - hour), None);
    }

    #[test]
    fn a_price_stays_while_the_item_does() {
        let body = include_str!("../../../core/tests/fixtures/trade/fetch.json");
        let fetched: serde_json::Value = serde_json::from_str(body).unwrap();
        let read = || OwnListing {
            item: fetched["result"][9]["item"].clone(),
            ..listing("a", "loot", 1)
        };
        let mut tab = tab();
        tab.update(&["a".into()], vec![read()]);
        assert_eq!(tab.items[0].price, Price::Waiting);
        tab.set_price("a", Price::Searched(2.0));
        tab.set_price("missing", Price::Searched(9.0));
        // Read again, unchanged: the price is kept.
        tab.update(&["a".into()], vec![read()]);
        assert_eq!(tab.items[0].price, Price::Searched(2.0));
        // Changed since: priced again.
        tab.items[0].text = Some("another item".into());
        tab.update(&["a".into()], vec![read()]);
        assert_eq!(tab.items[0].price, Price::Waiting);
    }
}
