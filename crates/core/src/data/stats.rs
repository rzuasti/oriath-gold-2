// Ported from Exiled Exchange 2 renderer/src/assets/data/interfaces.ts @ a025aebe (MIT).
//! Records of `stats.ndjson`: stats, and groups of stats that share a match string.

use std::collections::BTreeMap;

use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::item::ModifierType;

/// Trade-site stat ids by modifier type.
pub type TradeIds = BTreeMap<ModifierType, Vec<String>>;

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
    #[serde(default, deserialize_with = "decimals")]
    pub dp: Decimals,
    /// Which way a roll is better; decides the side of a search range.
    #[serde(default)]
    pub better: Better,
    pub trade: StatTrade,
}

/// Decimal places of a stat's rolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Decimals {
    /// Whole numbers.
    #[default]
    None,
    /// As many as the roll shows (`true` in the data).
    Auto,
    /// Fixed places (a number in the data).
    Places(u8),
}

impl Decimals {
    pub fn any(self) -> bool {
        self != Self::None
    }
}

/// Which way a roll of a stat is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Better {
    /// Higher is better (1 in the data).
    #[default]
    Positive,
    /// Lower is better (-1).
    Negative,
    /// Neither (0).
    Neutral,
}

impl<'de> Deserialize<'de> for Better {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match i64::deserialize(deserializer)? {
            n if n < 0 => Self::Negative,
            0 => Self::Neutral,
            _ => Self::Positive,
        })
    }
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
    /// Anointment oils, as emotion indexes (`"8,0,4"`).
    pub oils: Option<String>,
}

impl StatMatcher {
    /// Whether the game writes the stat as this line, with or without advanced descriptions.
    pub fn matches(&self, line: &str) -> bool {
        self.string == line || self.advanced.as_deref() == Some(line)
    }

    /// The lines the game writes the stat as.
    pub fn strings(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.string).chain(&self.advanced)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatTrade {
    /// Trade-site stat ids by modifier type. `null` in the data for a few stats.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub ids: TradeIds,
    /// The trade site searches it as `id|option`, by the matcher's value.
    #[serde(default)]
    pub option: bool,
    /// The trade site counts the roll with the opposite sign.
    #[serde(default)]
    pub inverted: bool,
}

impl Stat {
    /// A stat known only by its text, as the trade site lists it.
    pub fn from_text(text: &str, ids: TradeIds) -> Self {
        Self {
            stat_ref: text.to_owned(),
            matchers: vec![StatMatcher {
                string: text.to_owned(),
                advanced: None,
                negate: false,
                value: None,
                oils: None,
            }],
            dp: Decimals::None,
            better: Better::Positive,
            trade: StatTrade {
                ids,
                option: false,
                inverted: false,
            },
        }
    }
}

/// Only the ref and trade ids: enough to read parser output.
impl Serialize for Stat {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut stat = serializer.serialize_struct("Stat", 2)?;
        stat.serialize_field("ref", &self.stat_ref)?;
        stat.serialize_field("trade_ids", &self.trade.ids)?;
        stat.end()
    }
}

/// `true`, a number of places, or absent.
fn decimals<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimals, D::Error> {
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Bool(true) => Decimals::Auto,
        serde_json::Value::Number(n) => n
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .map_or(Decimals::Auto, Decimals::Places),
        _ => Decimals::None,
    })
}

fn null_as_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<TradeIds, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}
