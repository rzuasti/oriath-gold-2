// Ported from Exiled Exchange 2 renderer/src/assets/data/interfaces.ts @ a025aebe (MIT).
//! Records of `items.ndjson`: base types, uniques and gems.

use serde::de::{IntoDeserializer, value};
use serde::{Deserialize, Deserializer, Serialize};

use crate::item::ItemCategory;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Namespace {
    Item,
    Unique,
    Gem,
}

/// One record. Only the fields the parser uses are read.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct BaseType {
    /// Empty for the few unique records that have no name; those are not indexed.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ref_name: String,
    pub namespace: Namespace,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub craftable: Option<Craftable>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unique: Option<UniqueBase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<MapInfo>,
    /// The trade site's exchange id (`"divine"`); stackables have one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trade_tag: Option<String>,
    /// What a rune or soul core adds when socketed.
    #[serde(default, skip_serializing)]
    pub augment: Vec<RuneEffect>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Craftable {
    pub category: ItemCategory,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UniqueBase {
    /// Ref name of the base type.
    pub base: String,
    /// Stats every copy of the unique has; the rest vary between copies. `None` when the data does not say.
    #[serde(default, rename(deserialize = "fixedStats"), skip_serializing)]
    pub fixed_stats: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MapInfo {
    pub tier: Option<u8>,
}

/// One stat line a rune adds to items of some categories.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all(deserialize = "camelCase"))]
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

impl BaseType {
    /// A record that matches nothing; an item points at it until the parser finds its own.
    pub const NONE: BaseType = BaseType {
        name: String::new(),
        ref_name: String::new(),
        namespace: Namespace::Item,
        craftable: None,
        unique: None,
        map: None,
        trade_tag: None,
        augment: Vec::new(),
    };
}
