// Ported from Exiled Exchange 2 renderer/src/assets/data/interfaces.ts @ a025aebe (MIT).
//! Records of `stats.ndjson`: stats, and groups of stats that share a match string.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer};

use crate::item::ModifierType;

/// A stat or a group; groups pick one of their stats by the item's context.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum StatEntry {
    Group(StatGroup),
    Single(Stat),
}

impl StatEntry {
    pub fn stats(&self) -> &[Stat] {
        match self {
            Self::Group(group) => &group.stats,
            Self::Single(stat) => std::slice::from_ref(stat),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatGroup {
    pub resolve: Resolver,
    pub stats: Vec<Stat>,
}

/// How a group picks its stat. Each `test` has one entry per stat in the group.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "strat", rename_all = "kebab-case")]
pub enum Resolver {
    /// The first stat whose test (a category, a category set or a rarity) the item passes.
    Select { test: Vec<Option<String>> },
    /// Only the stats whose test the item passes.
    Filter { test: Vec<Option<String>> },
    /// The stat whose test is the item's ref name.
    WithRef { test: Vec<Option<String>> },
    /// The stat whose test names the modifier type and category.
    OnlyType {
        test: Vec<Option<BTreeMap<ModifierType, String>>>,
    },
    /// All stats, with their trade ids merged.
    TrivialMerge,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Stat {
    #[serde(rename = "ref")]
    pub stat_ref: String,
    pub matchers: Vec<StatMatcher>,
    /// Rolls have decimals. The data has `true`, or a number of decimals.
    #[serde(default, deserialize_with = "truthy")]
    pub dp: bool,
    pub trade: StatTrade,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatMatcher {
    pub string: String,
    /// The same line as the game writes it with advanced descriptions on.
    pub advanced: Option<String>,
    /// The line reads as the negative of the stat ("reduced" for "increased").
    #[serde(default)]
    pub negate: bool,
    /// A fixed value the line stands for (no number in the text).
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatTrade {
    /// Trade-site stat ids by modifier type. `null` in the data for a few stats.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub ids: BTreeMap<ModifierType, Vec<String>>,
}

fn truthy<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Bool(value) => value,
        serde_json::Value::Number(_) => true,
        _ => false,
    })
}

fn null_as_empty<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<ModifierType, Vec<String>>, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}
