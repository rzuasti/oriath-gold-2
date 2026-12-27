// Ported from Kalandra renderer/src/web/background/Prices.ts, price-source.ts and public/data/namespaceMap.json
// @ 32381f70 (AGPL-3.0).
//! Reference prices and currency rates read from the price service, all in divines.

mod display;
mod document;
mod key;

use std::collections::hash_map::{self, HashMap};

use url::Url;

pub use display::{Orb, Rates, Shown, rounded, shown};
pub use document::{Core, Document, Line, Overview, Sparkline};
pub use key::{PriceKey, currency_key, price_key};

use crate::data::{GameData, Namespace};
use crate::trade::transport::{Method, Request, Transport, TransportError};

/// A price file is far below this; anything larger is refused.
pub const BODY_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum PriceFileError {
    #[error("league {0:?} has no usable file name")]
    BadLeague(String),
    #[error("the price service URL must be https: {0}")]
    NotHttps(Url),
    #[error("price service answered {0}")]
    Status(u16),
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("price file: {0}")]
    Json(#[from] serde_json::Error),
    #[error("price file has no currency rates")]
    NoRates,
    #[error("price file is in {0}, not divines")]
    NotInDivines(String),
}

/// One poe.ninja category: what the service fetches and where its lines go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    /// poe.ninja's `type`.
    pub kind: &'static str,
    pub namespace: Namespace,
    /// On the currency exchange; else a stash overview.
    pub exchange: bool,
    /// The category's page on poe.ninja.
    pub ninja_path: &'static str,
}

const fn category(
    kind: &'static str,
    namespace: Namespace,
    exchange: bool,
    ninja_path: &'static str,
) -> Category {
    Category {
        kind,
        namespace,
        exchange,
        ninja_path,
    }
}

/// The categories priced, in the order the service fetches them.
pub const CATEGORIES: &[Category] = &[
    category("Currency", Namespace::Item, true, "currency"),
    category("Fragments", Namespace::Item, true, "fragments"),
    category("Abyss", Namespace::Item, true, "abyssal-bones"),
    category("UncutGems", Namespace::Item, true, "uncut-gems"),
    category(
        "LineageSupportGems",
        Namespace::Gem,
        true,
        "lineage-support-gems",
    ),
    category("Essences", Namespace::Item, true, "essences"),
    category("SoulCores", Namespace::Item, true, "soul-cores"),
    category("Idols", Namespace::Item, true, "idols"),
    category("Runes", Namespace::Item, true, "runes"),
    category("Ritual", Namespace::Item, true, "omens"),
    category("Expedition", Namespace::Item, true, "expedition"),
    category("Delirium", Namespace::Item, true, "distilled-emotions"),
    category("Breach", Namespace::Item, true, "breach-catalyst"),
    category("Verisium", Namespace::Item, true, "verisium"),
    category("UniqueWeapons", Namespace::Unique, false, "unique-weapons"),
    category("UniqueArmours", Namespace::Unique, false, "unique-armours"),
    category(
        "UniqueAccessories",
        Namespace::Unique,
        false,
        "unique-accessories",
    ),
    category("UniqueFlasks", Namespace::Unique, false, "unique-flasks"),
    category("UniqueCharms", Namespace::Unique, false, "unique-charms"),
    category("UniqueJewels", Namespace::Unique, false, "unique-jewels"),
    category("UniqueTablets", Namespace::Unique, false, "unique-tablets"),
    category(
        "UniqueSanctumRelics",
        Namespace::Unique,
        false,
        "unique-relics",
    ),
    category(
        "PrecursorTablets",
        Namespace::Item,
        false,
        "precursor-tablets",
    ),
];

/// A league's price file name: lowercase letters and digits only, so it is safe in a URL and a path.
pub fn league_file_name(league: &str) -> Result<String, PriceFileError> {
    let slug: String = league
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect();
    if slug.is_empty() || slug == "index" {
        return Err(PriceFileError::BadLeague(league.to_owned()));
    }
    Ok(format!("{slug}.json"))
}

/// A priced entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub divines: f64,
    /// The item's page on poe.ninja, under its category's path.
    pub details_id: Option<String>,
    pub category: &'static Category,
}

/// One league's price file, indexed.
#[derive(Debug, Clone, Default)]
pub struct PriceFile {
    rates: HashMap<String, f64>,
    entries: HashMap<PriceKey, Entry>,
}

impl PriceFile {
    /// Reads a price file. Lines without a usable price and categories the table does not list are left out; a
    /// file without rates or not in divines is refused.
    pub fn parse(body: &[u8]) -> Result<Self, PriceFileError> {
        let document: Document = serde_json::from_slice(body)?;
        Self::from_document(document)
    }

    pub fn from_document(document: Document) -> Result<Self, PriceFileError> {
        let core = document.core;
        if core.primary != "divine" {
            return Err(PriceFileError::NotInDivines(core.primary));
        }
        let rates: HashMap<String, f64> = core
            .rates
            .into_iter()
            .filter(|(_, rate)| usable(*rate))
            .collect();
        if rates.is_empty() {
            return Err(PriceFileError::NoRates);
        }
        let mut entries = HashMap::new();
        for overview in document.item_overviews {
            let Some(category) = CATEGORIES.iter().find(|c| c.kind == overview.kind) else {
                tracing::debug!(kind = overview.kind, "price file category not listed");
                continue;
            };
            for line in overview.lines {
                if !usable(line.primary_value) {
                    tracing::debug!(name = line.name, "price file line without a price");
                    continue;
                }
                let key = PriceKey {
                    namespace: category.namespace,
                    name: line.name,
                    variant: line.variant,
                };
                // The first usable line of a name wins.
                match entries.entry(key) {
                    hash_map::Entry::Occupied(entry) => {
                        tracing::debug!(name = entry.key().name, "price file line repeated");
                    }
                    hash_map::Entry::Vacant(entry) => {
                        entry.insert(Entry {
                            divines: line.primary_value,
                            details_id: line.details_id,
                            category,
                        });
                    }
                }
            }
        }
        Ok(Self { rates, entries })
    }

    pub fn get(&self, key: &PriceKey) -> Option<&Entry> {
        self.entries.get(key)
    }

    /// Units of a currency per divine (`exalted` → 541.6).
    pub fn rate(&self, currency: &str) -> Option<f64> {
        self.rates.get(currency).copied()
    }

    /// The Exalted and Chaos Orb rates, when the file has both.
    pub fn orb_rates(&self) -> Option<Rates> {
        Some(Rates {
            exalted: self.rate("exalted")?,
            chaos: self.rate("chaos")?,
        })
    }

    /// Divines per unit of a currency, by its trade tag; a divine is 1.
    pub fn divines_per(&self, data: &GameData, trade_tag: &str) -> Option<f64> {
        if trade_tag == "divine" {
            return Some(1.0);
        }
        Some(self.get(&currency_key(data, trade_tag)?)?.divines)
    }
}

fn usable(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

/// Downloads a league's price file from the price service at `base` (a folder URL, https only).
pub async fn download<T: Transport>(
    transport: &T,
    base: &Url,
    league: &str,
) -> Result<Vec<u8>, PriceFileError> {
    if base.scheme() != "https" {
        return Err(PriceFileError::NotHttps(base.clone()));
    }
    let file = league_file_name(league)?;
    let url = base
        .join(&file)
        .map_err(|_| PriceFileError::BadLeague(league.to_owned()))?;
    let response = transport
        .send(
            Request {
                method: Method::Get,
                url,
                body: None,
            },
            BODY_LIMIT,
        )
        .await?;
    if response.status != 200 {
        return Err(PriceFileError::Status(response.status));
    }
    Ok(response.body)
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra renderer/specs/web/prices.test.ts @ 32381f70 (AGPL-3.0).
    use super::*;
    use crate::trade::replay::Replay;

    const PRICE_FILE: &str = include_str!("../../prices/tests/fixtures/price_file.json");
    const LEAGUE_FILES: &str = include_str!("../../prices/tests/fixtures/league_files.json");

    fn key(namespace: Namespace, name: &str, variant: Option<&str>) -> PriceKey {
        PriceKey {
            namespace,
            name: name.into(),
            variant: variant.map(Into::into),
        }
    }

    fn divines(file: &PriceFile, key: PriceKey) -> Option<f64> {
        file.get(&key).map(|e| e.divines)
    }

    #[test]
    fn reads_the_price_file_the_price_service_writes() {
        let file = PriceFile::parse(PRICE_FILE.as_bytes()).unwrap();
        assert_eq!(file.rate("exalted"), Some(541.6));
        assert_eq!(file.rate("chaos"), Some(8.53));
        assert_eq!(
            divines(&file, key(Namespace::Item, "Exalted Orb", None)),
            Some(0.001846)
        );
        let redbeak = file
            .get(&key(Namespace::Unique, "Redbeak", Some("Shortsword")))
            .unwrap();
        assert_eq!(redbeak.details_id.as_deref(), Some("redbeak-shortsword"));
        assert_eq!(redbeak.category.ninja_path, "unique-weapons");
        assert_eq!(
            divines(&file, key(Namespace::Item, "Ritual Tablet", Some("Magic"))),
            Some(0.193)
        );
        assert_eq!(
            divines(&file, key(Namespace::Unique, "Exalted Orb", None)),
            None
        );
        // A key matches only the same variant.
        assert_eq!(
            divines(&file, key(Namespace::Item, "Ritual Tablet", None)),
            None
        );
    }

    #[test]
    fn refuses_a_file_without_rates() {
        let text = PRICE_FILE.replace("{\"rates\":", "{\"values\":");
        assert!(matches!(
            PriceFile::parse(text.as_bytes()),
            Err(PriceFileError::Json(_))
        ));
        let empty = PRICE_FILE.replace(
            "\"rates\":{\"exalted\":541.6,\"chaos\":8.53}",
            "\"rates\":{\"exalted\":0}",
        );
        assert!(matches!(
            PriceFile::parse(empty.as_bytes()),
            Err(PriceFileError::NoRates)
        ));
    }

    #[test]
    fn refuses_a_file_not_in_divines() {
        let text = PRICE_FILE.replace("\"primary\":\"divine\"", "\"primary\":\"exalted\"");
        assert!(matches!(
            PriceFile::parse(text.as_bytes()),
            Err(PriceFileError::NotInDivines(p)) if p == "exalted"
        ));
    }

    #[test]
    fn leaves_out_a_category_the_table_does_not_list() {
        let text = PRICE_FILE.replace("{\"type\":\"UniqueWeapons\"", "{\"type\":\"UniqueSwords\"");
        let file = PriceFile::parse(text.as_bytes()).unwrap();
        assert_eq!(
            divines(&file, key(Namespace::Unique, "Redbeak", Some("Shortsword"))),
            None
        );
        assert!(divines(&file, key(Namespace::Item, "Exalted Orb", None)).is_some());
    }

    #[test]
    fn leaves_out_lines_without_a_usable_price() {
        let text = PRICE_FILE.replace("\"primaryValue\":0.001846", "\"primaryValue\":-1");
        let file = PriceFile::parse(text.as_bytes()).unwrap();
        assert_eq!(
            divines(&file, key(Namespace::Item, "Exalted Orb", None)),
            None
        );
    }

    #[test]
    fn the_first_usable_line_of_a_name_wins() {
        let twice = PRICE_FILE.replace("\"name\":\"Chaos Orb\"", "\"name\":\"Exalted Orb\"");
        let file = PriceFile::parse(twice.as_bytes()).unwrap();
        assert_eq!(
            divines(&file, key(Namespace::Item, "Exalted Orb", None)),
            Some(0.001846)
        );
        // Kalandra's text search would find the first line and no price.
        let unusable = twice.replace("\"primaryValue\":0.001846", "\"primaryValue\":0");
        let file = PriceFile::parse(unusable.as_bytes()).unwrap();
        assert_eq!(
            divines(&file, key(Namespace::Item, "Exalted Orb", None)),
            Some(0.1173)
        );
    }

    #[test]
    fn names_league_files_the_way_the_price_service_does() {
        let cases: HashMap<String, String> = serde_json::from_str(LEAGUE_FILES).unwrap();
        for (league, file) in cases {
            assert_eq!(league_file_name(&league).unwrap(), file, "{league}");
        }
        for league in ["", "index", "../", "Index"] {
            assert!(league_file_name(league).is_err(), "{league:?}");
        }
    }

    #[test]
    fn every_category_kind_is_listed_once() {
        for (i, a) in CATEGORIES.iter().enumerate() {
            assert!(
                CATEGORIES[i + 1..].iter().all(|b| b.kind != a.kind),
                "{}",
                a.kind
            );
        }
        assert_eq!(CATEGORIES.len(), 23);
    }

    #[test]
    fn converts_currencies_by_trade_tag() {
        let data = &*crate::filters::test_support::DATA;
        let file = PriceFile::parse(PRICE_FILE.as_bytes()).unwrap();
        assert_eq!(file.divines_per(data, "divine"), Some(1.0));
        assert_eq!(file.divines_per(data, "exalted"), Some(0.001846));
        assert_eq!(file.divines_per(data, "chaos"), Some(0.1173));
        assert_eq!(file.divines_per(data, "nothing"), None);
    }

    async fn download_from(
        replay: &Replay,
        base: &str,
        league: &str,
    ) -> Result<Vec<u8>, PriceFileError> {
        download(replay, &Url::parse(base).unwrap(), league).await
    }

    #[tokio::test]
    async fn downloads_the_league_file_from_the_service_folder() {
        let replay = Replay::default().answer(200, &[], PRICE_FILE);
        let body = download_from(&replay, "https://prices.example/prices/", "Runes of Aldur")
            .await
            .unwrap();
        assert_eq!(body, PRICE_FILE.as_bytes());
        let requests = replay.requests.lock().unwrap();
        assert_eq!(
            requests[0].url.as_str(),
            "https://prices.example/prices/runesofaldur.json"
        );
    }

    #[tokio::test]
    async fn a_download_fails_on_an_error_status_or_plain_http() {
        let replay = Replay::default().answer(404, &[], "");
        assert!(matches!(
            download_from(&replay, "https://prices.example/", "Standard").await,
            Err(PriceFileError::Status(404))
        ));
        assert!(matches!(
            download_from(&Replay::default(), "http://prices.example/", "Standard").await,
            Err(PriceFileError::NotHttps(_))
        ));
    }
}
