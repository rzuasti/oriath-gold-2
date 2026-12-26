// Ported from Exiled Exchange 2 renderer/src/assets/data/interfaces.ts @ a025aebe (MIT).
//! Records of `items.ndjson`: base types, uniques and gems.

use serde::de::{IntoDeserializer, value};
use serde::{Deserialize, Deserializer};

use crate::item::ItemCategory;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Namespace {
    Item,
    Unique,
    Gem,
}

/// One record. Only the fields the parser uses are read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseType {
    /// Empty for the few unique records that have no name; those are not indexed.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ref_name: String,
    pub namespace: Namespace,
    pub craftable: Option<Craftable>,
    pub unique: Option<UniqueBase>,
    pub map: Option<MapInfo>,
    /// What a rune or soul core adds when socketed.
    #[serde(default)]
    pub augment: Vec<RuneEffect>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Craftable {
    pub category: ItemCategory,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UniqueBase {
    /// Ref name of the base type.
    pub base: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MapInfo {
    pub tier: Option<u8>,
}

/// One stat line a rune adds to items of some categories.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuneEffect {
    #[serde(deserialize_with = "rune_categories")]
    pub categories: Vec<ItemCategory>,
    pub string: String,
    pub values: Vec<f64>,
    pub trade_id: Option<Vec<String>>,
    pub socket_bound: bool,
}

/// Rune categories, with `TowerShield` read as tower shields and categories no item has (`Claw`) left out.
fn rune_categories<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<ItemCategory>, D::Error> {
    let names = Vec::<String>::deserialize(deserializer)?;
    Ok(names
        .iter()
        .map(|name| match name.as_str() {
            // Items call them "Shield" (decision 31).
            "TowerShield" => ItemCategory::TowerShield,
            other => {
                let other: value::StrDeserializer<'_, value::Error> = other.into_deserializer();
                ItemCategory::deserialize(other).unwrap_or(ItemCategory::Unknown)
            }
        })
        .filter(|category| *category != ItemCategory::Unknown)
        .collect())
}
