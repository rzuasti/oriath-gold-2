//! The price-check panel's state: plain data the view draws and edits, and the rules for searching.

use std::time::{Duration, SystemTime};

use og_core::estimate::Estimate;
use og_core::filters::{ItemFilters, PresetKind, Presets, StatFilter};
use og_core::item::Rarity;
use og_core::prices::Rates;
use og_core::trade::check::{ExchangeResult, Row};
use og_core::trade::client::site_url;

/// The item at the top of the panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub name: String,
    pub base: String,
    pub rarity: Option<Rarity>,
    /// How many the stack holds.
    pub stack: Option<u32>,
    /// The price of one in the price file, in divines.
    pub reference: Option<f64>,
}

/// What a search found.
#[derive(Debug, Clone, PartialEq)]
pub enum Results {
    Listings {
        query_id: String,
        total: u32,
        /// Listings found but not loaded.
        left: usize,
        rows: Vec<Row>,
        estimate: Option<Estimate>,
    },
    Offers(ExchangeResult),
}

impl Results {
    fn query_id(&self) -> &str {
        match self {
            Self::Listings { query_id, .. } => query_id,
            Self::Offers(offers) => &offers.query_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Filters changed since the last search: the Search button waits.
    Ready,
    Searching,
    Done(Results),
    /// A search would have waited for the rate limits; none was sent.
    RateLimited {
        until: SystemTime,
    },
    /// The trade site answers this search only for a signed-in user.
    SignIn,
    Failed(String),
}

impl Status {
    /// Whether a search may be sent now: none is running or shown, and a rate limit is over.
    pub fn can_search(&self, now: SystemTime) -> bool {
        match self {
            Self::Ready | Self::Failed(_) => true,
            Self::RateLimited { until } => seconds_left(*until, now) == 0,
            Self::Searching | Self::Done(_) | Self::SignIn => false,
        }
    }
}

/// What the user asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Search {
        generation: u64,
        item: Box<ItemFilters>,
        stats: Vec<StatFilter>,
        /// With the next page of listings.
        more: bool,
    },
    Open(String),
    /// Open the trade site's login.
    SignIn,
    Close,
}

/// A price check in the panel.
#[derive(Debug, Clone)]
pub struct Panel {
    /// Which price check this is: the widgets of one keep no state for the next.
    pub check: u64,
    pub header: Header,
    pub presets: Presets,
    pub status: Status,
    /// Loading more listings under the results; never `Done`.
    pub more: Status,
    /// Exalted and Chaos Orbs per divine, when the price file is loaded.
    pub rates: Option<Rates>,
    pub league: String,
    /// Shows the filters hidden by default.
    pub show_hidden: bool,
    generation: u64,
}

impl Panel {
    pub fn new(
        check: u64,
        header: Header,
        presets: Presets,
        rates: Option<Rates>,
        league: String,
    ) -> Self {
        Self {
            check,
            header,
            presets,
            status: Status::Ready,
            more: Status::Ready,
            rates,
            league,
            show_hidden: false,
            generation: 0,
        }
    }

    pub fn active(&self) -> PresetKind {
        self.presets.active
    }

    /// Starts a search with the active preset's filters; results of earlier searches are dropped from now on.
    pub fn search(&mut self) -> Action {
        self.status = Status::Searching;
        self.more = Status::Ready;
        self.request(false)
    }

    /// Asks for the next page of listings; the ones shown stay.
    pub fn load_more(&mut self) -> Action {
        self.more = Status::Searching;
        self.request(true)
    }

    fn request(&mut self, more: bool) -> Action {
        self.generation += 1;
        let preset = self.presets.active();
        Action::Search {
            generation: self.generation,
            item: Box::new(preset.item.clone()),
            stats: preset.stats.clone(),
            more,
        }
    }

    /// A search's outcome; `false` when a later search replaced it.
    pub fn finish(&mut self, generation: u64, status: Status) -> bool {
        if generation != self.generation {
            return false;
        }
        if self.status == Status::Searching {
            self.status = status;
        } else if self.more == Status::Searching {
            match status {
                Status::Done(_) => {
                    self.status = status;
                    self.more = Status::Ready;
                }
                _ => self.more = status,
            }
        } else {
            return false;
        }
        true
    }

    /// A filter changed: the results no longer match, a running search's neither, and Search waits.
    pub fn edited(&mut self) {
        self.generation += 1;
        self.status = Status::Ready;
        self.more = Status::Ready;
    }

    pub fn choose(&mut self, kind: PresetKind) {
        if self.presets.active != kind && self.presets.presets.iter().any(|p| p.kind == kind) {
            self.presets.active = kind;
            self.edited();
        }
    }

    /// The search on the trade site, once there are results.
    pub fn trade_url(&self) -> Option<String> {
        let Status::Done(results) = &self.status else {
            return None;
        };
        let exchange = matches!(results, Results::Offers(_));
        Some(site_url(exchange, &self.league, results.query_id()).into())
    }
}

/// Seconds left before a request can be sent, rounded up.
pub fn seconds_left(until: SystemTime, now: SystemTime) -> u64 {
    let left = until.duration_since(now).unwrap_or(Duration::ZERO);
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

#[cfg(test)]
pub(crate) mod tests {
    use og_core::filters::{Preset, Search};

    use super::*;

    pub(crate) fn panel() -> Panel {
        let preset = |kind| Preset {
            kind,
            item: ItemFilters::new(Search {
                name: None,
                base_type: Some("Kamasan Tiara".into()),
            }),
            stats: Vec::new(),
        };
        Panel::new(
            1,
            Header {
                name: "Doom Crown".into(),
                base: "Kamasan Tiara".into(),
                rarity: Some(Rarity::Rare),
                stack: None,
                reference: None,
            },
            Presets {
                active: PresetKind::Default,
                presets: vec![preset(PresetKind::Default), preset(PresetKind::BaseItem)],
            },
            None,
            "Conquerors of Wraeclast".into(),
        )
    }

    fn done() -> Status {
        Status::Done(Results::Listings {
            query_id: "abc".into(),
            total: 0,
            left: 90,
            rows: Vec::new(),
            estimate: None,
        })
    }

    fn generation(action: Action) -> u64 {
        match action {
            Action::Search { generation, .. } => generation,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_search_takes_the_active_preset_and_shows_its_results() {
        let mut panel = panel();
        let Action::Search { item, .. } = panel.search() else {
            panic!("not a search");
        };
        assert_eq!(item.search.base_type.as_deref(), Some("Kamasan Tiara"));
        assert_eq!(panel.status, Status::Searching);
        assert!(panel.finish(1, done()));
        assert_eq!(panel.status, done());
    }

    #[test]
    fn results_of_an_earlier_search_are_dropped() {
        let mut panel = panel();
        let first = generation(panel.search());
        let second = generation(panel.search());
        assert!(!panel.finish(first, done()));
        assert_eq!(panel.status, Status::Searching);
        assert!(panel.finish(second, done()));
    }

    #[test]
    fn an_edit_clears_the_results_and_drops_a_running_search() {
        let mut panel = panel();
        let first = generation(panel.search());
        panel.finish(first, done());
        panel.edited();
        assert_eq!(panel.status, Status::Ready);
        let running = generation(panel.search());
        panel.edited();
        assert!(!panel.finish(running, done()));
        assert_eq!(panel.status, Status::Ready);
    }

    #[test]
    fn choosing_a_preset_waits_for_search() {
        let mut panel = panel();
        let first = generation(panel.search());
        panel.finish(first, done());
        panel.choose(PresetKind::BaseItem);
        assert_eq!(panel.active(), PresetKind::BaseItem);
        assert_eq!(panel.status, Status::Ready);
        // A preset the item does not have is ignored.
        panel.choose(PresetKind::Exact);
        assert_eq!(panel.active(), PresetKind::BaseItem);
    }

    #[test]
    fn links_the_results_on_the_trade_site() {
        let mut panel = panel();
        assert_eq!(panel.trade_url(), None);
        let generation = generation(panel.search());
        panel.finish(generation, done());
        assert_eq!(
            panel.trade_url().as_deref(),
            Some("https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast/abc")
        );
    }

    #[test]
    fn counts_down_the_rate_limit_in_whole_seconds() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let until = now + Duration::from_millis(2500);
        assert_eq!(seconds_left(until, now), 3);
        assert_eq!(seconds_left(until, now + Duration::from_secs(5)), 0);
    }

    #[test]
    fn a_search_waits_for_the_one_running_and_for_the_rate_limit() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let limited = |until| Status::RateLimited { until };
        assert!(Status::Ready.can_search(now));
        assert!(Status::Failed("offline".into()).can_search(now));
        assert!(limited(now).can_search(now));
        assert!(!limited(now + Duration::from_millis(1)).can_search(now));
        assert!(!Status::Searching.can_search(now));
        assert!(!Status::SignIn.can_search(now));
        assert!(!done().can_search(now));
    }

    #[test]
    fn the_results_stay_while_more_load() {
        let mut panel = panel();
        let first = generation(panel.search());
        panel.finish(first, done());
        let action = panel.load_more();
        assert!(matches!(action, Action::Search { more: true, .. }));
        let second = generation(action);
        assert_eq!((&panel.status, &panel.more), (&done(), &Status::Searching));
        let failed = Status::Failed("offline".into());
        assert!(panel.finish(second, failed.clone()));
        assert_eq!((&panel.status, &panel.more), (&done(), &failed));
        let third = generation(panel.load_more());
        assert!(panel.finish(third, done()));
        assert_eq!(panel.more, Status::Ready);
        // An edit drops the page still loading.
        let fourth = generation(panel.load_more());
        panel.edited();
        assert!(!panel.finish(fourth, done()));
    }
}
