//! The price-check panel's state: plain data the view draws and edits, and the rules for searching.

use std::time::{Duration, SystemTime};

use og_core::estimate::Estimate;
use og_core::filters::{ItemFilters, PresetKind, Presets, StatFilter};
use og_core::item::Rarity;
use og_core::prices::Rates;
use og_core::trade::check::{ExchangeResult, Row};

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
        /// The rate limits stopped the paging early.
        partial: bool,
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
    Failed(String),
}

/// What the user asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Search {
        generation: u64,
        item: Box<ItemFilters>,
        stats: Vec<StatFilter>,
    },
    Open(String),
    Close,
}

/// A price check in the panel.
#[derive(Debug, Clone)]
pub struct Panel {
    pub header: Header,
    pub presets: Presets,
    pub status: Status,
    /// Exalted and Chaos Orbs per divine, when the price file is loaded.
    pub rates: Option<Rates>,
    pub league: String,
    /// Shows the filters hidden by default.
    pub show_hidden: bool,
    generation: u64,
}

impl Panel {
    pub fn new(header: Header, presets: Presets, rates: Option<Rates>, league: String) -> Self {
        Self {
            header,
            presets,
            status: Status::Ready,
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
        self.generation += 1;
        self.status = Status::Searching;
        let preset = self.presets.active();
        Action::Search {
            generation: self.generation,
            item: Box::new(preset.item.clone()),
            stats: preset.stats.clone(),
        }
    }

    /// A search's outcome; `false` when a later search replaced it.
    pub fn finish(&mut self, generation: u64, status: Status) -> bool {
        if generation != self.generation || self.status != Status::Searching {
            return false;
        }
        self.status = status;
        true
    }

    /// A filter changed: the results no longer match, a running search's neither, and Search waits.
    pub fn edited(&mut self) {
        self.generation += 1;
        self.status = Status::Ready;
    }

    pub fn choose(&mut self, kind: PresetKind) {
        if self.presets.active != kind && self.presets.presets.iter().any(|p| p.kind == kind) {
            self.presets.active = kind;
            self.edited();
        }
    }

    pub fn preset_mut(&mut self) -> &mut og_core::filters::Preset {
        let active = self.presets.active;
        self.presets
            .presets
            .iter_mut()
            .find(|p| p.kind == active)
            .expect("the active preset exists")
    }

    /// The search on the trade site, once there are results.
    pub fn trade_url(&self) -> Option<String> {
        let Status::Done(results) = &self.status else {
            return None;
        };
        let kind = match results {
            Results::Listings { .. } => "search",
            Results::Offers(_) => "exchange",
        };
        Some(format!(
            "https://www.pathofexile.com/trade2/{kind}/poe2/{}/{}",
            path_segment(&self.league),
            path_segment(results.query_id())
        ))
    }

    /// Seconds left before a search can be sent, rounded up; `None` when not rate limited.
    pub fn wait(&self, now: SystemTime) -> Option<u64> {
        let Status::RateLimited { until } = self.status else {
            return None;
        };
        let left = until.duration_since(now).unwrap_or(Duration::ZERO);
        Some(left.as_secs() + u64::from(left.subsec_nanos() > 0))
    }
}

/// Percent-encodes everything but unreserved characters, for one URL path segment.
fn path_segment(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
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
            partial: false,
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
        let mut panel = panel();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let generation = generation(panel.search());
        panel.finish(
            generation,
            Status::RateLimited {
                until: now + Duration::from_millis(2500),
            },
        );
        assert_eq!(panel.wait(now), Some(3));
        assert_eq!(panel.wait(now + Duration::from_secs(5)), Some(0));
    }
}
