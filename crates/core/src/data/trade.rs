// Ported from Exiled Exchange 2 renderer/src/web/background/TradeData.ts and renderer/src/assets/data/index.ts
// (loadTradeData) @ a025aebe (MIT).
//! The trade site's item and stat lists: a fallback for what the synced data does not have yet.
//!
//! Built from the bodies of `/api/trade2/data/items` and `/api/trade2/data/stats`; fetching them is the trade
//! client's job.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use super::{BaseType, Craftable, DataError, Namespace, TradeIds, UniqueBase};
use crate::item::{ItemCategory, ModifierType, Rarity};

pub struct TradeData {
    /// Every item type and full unique name ("Name Base Type").
    items: HashSet<String>,
    /// Stat text to trade ids, by the stat group's modifier type.
    stats: HashMap<String, TradeIds>,
    /// Lines in the longest stat text.
    max_stat_lines: usize,
}

#[derive(Deserialize)]
struct Response<T> {
    result: Vec<Group<T>>,
}

#[derive(Deserialize)]
struct Group<T> {
    id: String,
    entries: Vec<T>,
}

#[derive(Deserialize)]
struct ItemEntry {
    #[serde(rename = "type")]
    item_type: Option<String>,
    text: Option<String>,
}

#[derive(Deserialize)]
struct StatEntry {
    id: String,
    text: String,
}

impl TradeData {
    pub fn from_api(items: &str, stats: &str) -> Result<Self, DataError> {
        let json = |what| move |source| DataError::TradeJson { what, source };
        let items: Response<ItemEntry> = serde_json::from_str(items).map_err(json("items"))?;
        let stats: Response<StatEntry> = serde_json::from_str(stats).map_err(json("stats"))?;

        let items = items
            .result
            .into_iter()
            .flat_map(|group| group.entries)
            .flat_map(|entry| entry.item_type.into_iter().chain(entry.text))
            .collect();
        let mut by_text: HashMap<String, TradeIds> = HashMap::new();
        for group in stats.result {
            let Some(mod_type) = ModifierType::from_name(&group.id) else {
                tracing::debug!(group = group.id, "unknown trade stat group");
                continue;
            };
            for entry in group.entries {
                by_text
                    .entry(entry.text)
                    .or_default()
                    .entry(mod_type)
                    .or_default()
                    .push(entry.id);
            }
        }
        Ok(Self {
            items,
            max_stat_lines: by_text
                .keys()
                .map(|text| text.lines().count())
                .max()
                .unwrap_or(1),
            stats: by_text,
        })
    }

    /// A stand-in record for an item the trade site knows but the synced data does not.
    ///
    /// `force_craftable` marks a found name craftable even without a category, as the magic-name search needs.
    pub fn base_type(
        &self,
        name: &str,
        base_type: Option<&str>,
        rarity: Option<Rarity>,
        category: Option<ItemCategory>,
        force_craftable: bool,
    ) -> Option<BaseType> {
        let record = |name: &str, namespace| BaseType {
            name: name.to_owned(),
            ref_name: name.to_owned(),
            namespace,
            ..BaseType::NONE
        };
        if category == Some(ItemCategory::Gem) {
            self.items
                .contains(name)
                .then(|| record(name, Namespace::Gem))
        } else if rarity == Some(Rarity::Unique) {
            let base_type = base_type?;
            self.items
                .contains(&format!("{name} {base_type}"))
                .then(|| BaseType {
                    unique: Some(UniqueBase {
                        base: base_type.to_owned(),
                    }),
                    ..record(name, Namespace::Unique)
                })
        } else if let Some(base_type) = base_type {
            self.items.contains(base_type).then(|| BaseType {
                craftable: Some(Craftable {
                    category: ItemCategory::Unknown,
                }),
                ..record(base_type, Namespace::Item)
            })
        } else {
            let category = category.or(force_craftable.then_some(ItemCategory::Unknown));
            self.items.contains(name).then(|| BaseType {
                craftable: category.map(|category| Craftable { category }),
                ..record(name, Namespace::Item)
            })
        }
    }

    /// Trade ids of a stat text, by modifier type.
    pub fn stat_ids(&self, text: &str) -> Option<&TradeIds> {
        self.stats.get(text)
    }

    /// Lines in the longest stat text.
    pub fn max_stat_lines(&self) -> usize {
        self.max_stat_lines
    }
}
