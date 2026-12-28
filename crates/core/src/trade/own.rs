// Ported from Kalandra app/renderer/src/web/stash-prices/stash-listings.ts @ 584d817 (AGPL-3.0).
//! The user's own listings: the search for those without a price, and where each is in the stash.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The kinds the site sorts items into, to split a search that finds more than it returns.
pub const CATEGORIES: [&str; 7] = [
    "armour",
    "weapon",
    "accessory",
    "jewel",
    "map",
    "flask",
    "gem",
];

/// The body of a search for an account's listings without a price, which the site leaves out unless asked.
pub(super) fn search(account: &str, category: Option<&str>, oldest_first: bool) -> Value {
    let mut body = json!({
        "query": {
            "status": { "option": "any" },
            "filters": { "trade_filters": { "filters": {
                "account": { "input": account },
                "sale_type": { "option": "unpriced" },
            } } },
        },
        "sort": { "indexed": if oldest_first { "asc" } else { "desc" } },
    });
    if let Some(category) = category {
        body["query"]["filters"]["type_filters"] =
            json!({ "filters": { "category": { "option": category } } });
    }
    body
}

/// One listing without a price: its tab, its cells there, and the item as the site sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnListing {
    pub id: String,
    /// When it was listed (RFC 3339, UTC), so later ones sort after.
    pub indexed: String,
    pub tab: String,
    pub cells: Cells,
    pub item: Value,
}

/// An item's cells in a tab, counted from the top left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cells {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Cells {
    /// A quad tab's side; anything past it is not a place in a tab.
    const SIDE: u32 = 24;

    fn in_tab(self) -> bool {
        let fits = |at: u32, size: u32| size > 0 && at < Self::SIDE && size <= Self::SIDE - at;
        fits(self.x, self.w) && fits(self.y, self.h)
    }
}

#[derive(Deserialize)]
struct Response {
    result: Vec<Value>,
}

#[derive(Deserialize)]
struct Raw {
    id: String,
    #[serde(default)]
    gone: bool,
    listing: RawListing,
    item: Value,
}

#[derive(Deserialize)]
struct RawListing {
    indexed: String,
    price: Option<Value>,
    stash: RawPlace,
}

#[derive(Deserialize)]
struct RawPlace {
    name: String,
    x: u32,
    y: u32,
}

#[derive(Deserialize)]
struct RawSize {
    w: u32,
    h: u32,
}

/// Reads a fetch response. Listings that are gone, priced or unreadable are left out.
pub(super) fn read(body: &[u8]) -> Result<Vec<OwnListing>, serde_json::Error> {
    let response: Response = serde_json::from_slice(body)?;
    Ok(response.result.into_iter().filter_map(listing).collect())
}

fn listing(result: Value) -> Option<OwnListing> {
    if result.is_null() {
        return None;
    }
    let read = serde_json::from_value::<Raw>(result)
        .and_then(|raw| Ok((RawSize::deserialize(&raw.item)?, raw)));
    let (size, raw) = match read {
        Ok(read) => read,
        Err(error) => {
            tracing::warn!(%error, "own listing left out");
            return None;
        }
    };
    let cells = Cells {
        x: raw.listing.stash.x,
        y: raw.listing.stash.y,
        w: size.w,
        h: size.h,
    };
    (!raw.gone && raw.listing.price.is_none() && cells.in_tab()).then_some(OwnListing {
        id: raw.id,
        indexed: raw.listing.indexed,
        tab: raw.listing.stash.name,
        cells,
        item: raw.item,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_the_account_s_listings_without_a_price() {
        assert_eq!(
            search("Name#1234", None, false).to_string(),
            r#"{"query":{"filters":{"trade_filters":{"filters":{"account":{"input":"Name#1234"},"sale_type":{"option":"unpriced"}}}},"status":{"option":"any"}},"sort":{"indexed":"desc"}}"#
        );
        let weapons = search("Name#1234", Some("weapon"), true);
        assert_eq!(weapons["sort"]["indexed"], "asc");
        assert_eq!(
            weapons["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
            "weapon"
        );
    }

    #[test]
    fn reads_the_place_of_each_listing_still_without_a_price() {
        let mut body: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/trade/fetch.json")).unwrap();
        let results = body["result"].as_array_mut().unwrap();
        results.truncate(6);
        // 0 keeps its price; the others lose it.
        for result in &mut results[1..] {
            result["listing"].as_object_mut().unwrap().remove("price");
        }
        results[2]["gone"] = json!(true);
        results[3]["listing"]
            .as_object_mut()
            .unwrap()
            .remove("stash");
        results[4]["listing"]["stash"]["x"] = json!(4_000_000_000_u32);
        results.push(Value::Null);
        let read = read(body.to_string().as_bytes()).unwrap();
        let places: Vec<_> = read.iter().map(|l| (l.tab.as_str(), l.cells)).collect();
        let cells = |x, y| Cells { x, y, w: 2, h: 4 };
        assert_eq!(places, [("1 Alchem", cells(4, 0)), ("7", cells(10, 8))]);
        assert_eq!(read[0].item["typeLine"], "Crumbling Maul");
        assert!(super::read(b"{}").is_err());
    }
}
