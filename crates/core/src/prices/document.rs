// Ported from Kalandra priceService/price_service/transform.py (the file it writes) and
// renderer/src/web/background/Prices.ts (the types it reads) @ 32381f70 (AGPL-3.0).
//! The price file as JSON: written by `og-prices`, read by the app. Every price is in divines.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub core: Core,
    #[serde(rename = "itemOverviews")]
    pub item_overviews: Vec<Overview>,
}

/// Currency rates: units of each currency per divine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Core {
    pub rates: BTreeMap<String, f64>,
    pub primary: String,
    pub secondary: String,
}

/// One poe.ninja category.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overview {
    #[serde(rename = "type")]
    pub kind: String,
    pub lines: Vec<Line>,
}

/// One priced item. Exchange lines carry the volume fields; stash lines a variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// Divines per item.
    pub primary_value: f64,
    #[serde(default)]
    pub details_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_primary_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_volume_currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_volume_rate: Option<f64>,
    #[serde(default)]
    pub sparkline: Sparkline,
}

/// The price trend over the last days.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sparkline {
    pub total_change: f64,
    pub data: Vec<Option<f64>>,
}
