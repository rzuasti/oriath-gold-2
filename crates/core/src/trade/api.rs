// Ported from Exiled Exchange 2 renderer/src/web/price-check/trade/pathofexile-trade.ts and pathofexile-bulk.ts
// (request and response types) @ a025aebe (MIT).
//! The trade site's request and response bodies: typed, only the fields used, unknown fields ignored.

use serde::{Deserialize, Serialize};

/// `POST /api/trade2/search/{league}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchRequest {
    pub query: Query,
    pub sort: Sort,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Query {
    pub status: OptionValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
    pub stats: Vec<StatGroup>,
    #[serde(skip_serializing_if = "Filters::is_empty")]
    pub filters: Filters,
}

/// `{"option": "…"}`, the site's shape for a choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OptionValue {
    pub option: String,
}

impl OptionValue {
    pub fn new(option: &str) -> Self {
        Self {
            option: option.to_owned(),
        }
    }

    /// The site's yes/no choice: `"true"` or `"false"`.
    pub fn flag(value: bool) -> Self {
        Self::new(if value { "true" } else { "false" })
    }
}

/// A minimum and a maximum; either may be left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Range {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

impl Range {
    pub fn min(min: f64) -> Self {
        Self {
            min: Some(min),
            max: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatGroup {
    #[serde(rename = "type")]
    pub group_type: GroupType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Range>,
    pub filters: Vec<StatEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
}

impl StatGroup {
    pub fn and() -> Self {
        Self {
            group_type: GroupType::And,
            value: None,
            filters: Vec::new(),
            disabled: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupType {
    And,
    Not,
    Count,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatEntry {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
}

/// The search's filter groups; each is sent only when it has a filter.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Filters {
    #[serde(skip_serializing_if = "Group::is_empty")]
    pub type_filters: Group<TypeFilters>,
    #[serde(skip_serializing_if = "Group::is_empty")]
    pub equipment_filters: Group<EquipmentFilters>,
    #[serde(skip_serializing_if = "Group::is_empty")]
    pub req_filters: Group<ReqFilters>,
    #[serde(skip_serializing_if = "Group::is_empty")]
    pub map_filters: Group<MapFilters>,
    #[serde(skip_serializing_if = "Group::is_empty")]
    pub misc_filters: Group<MiscFilters>,
    #[serde(skip_serializing_if = "Group::is_empty")]
    pub trade_filters: Group<TradeFilters>,
}

impl Filters {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Group<T> {
    pub filters: T,
}

impl<T: Default + PartialEq> Group<T> {
    pub fn is_empty(&self) -> bool {
        self.filters == T::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TypeFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<OptionValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<OptionValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ilvl: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<Range>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EquipmentFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ar: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ev: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub es: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dps: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdps: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edps: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crit: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aps: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spirit: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reload_time: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rune_sockets: Option<Range>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ReqFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lvl: Option<Range>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MapFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_tier: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_revives: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_packsize: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_magic_monsters: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_rare_monsters: Option<Range>,
    /// Waystone drop chance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_bonus: Option<Range>,
    /// Item rarity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_iir: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ultimatum_hint: Option<OptionValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MiscFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gem_level: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area_level: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identified: Option<OptionValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unidentified_tier: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrupted: Option<OptionValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub twice_corrupted: Option<OptionValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fractured_item: Option<OptionValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<OptionValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sanctified: Option<OptionValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub veiled: Option<OptionValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TradeFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collapse: Option<OptionValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sort {
    pub price: &'static str,
}

impl Default for Sort {
    fn default() -> Self {
        Self { price: "asc" }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SearchResponse {
    /// The query id, needed to fetch its listings.
    pub id: String,
    /// Listing ids, cheapest first.
    pub result: Vec<String>,
    pub total: u32,
    /// The site gave up matching exactly (too broad a search).
    #[serde(default)]
    pub inexact: bool,
}

/// `GET /api/trade2/fetch/{ids}?query={id}`. A listing gone since the search is `null`.
#[derive(Debug, Deserialize)]
pub(crate) struct FetchResponse {
    result: Vec<serde_json::Value>,
}

impl FetchResponse {
    /// The listings, in order. One that is gone or does not read is left out: the others still stand.
    pub(crate) fn listings(self) -> Vec<Listing> {
        let read = |listing: serde_json::Value| match serde_json::from_value::<RawListing>(listing)
        {
            Ok(raw) => Some(Listing::from(raw)),
            Err(error) => {
                tracing::warn!(%error, "listing left out");
                None
            }
        };
        let listed = self.result.into_iter().filter(|listing| !listing.is_null());
        listed.filter_map(read).collect()
    }
}

#[derive(Debug, Deserialize)]
struct RawListing {
    id: String,
    listing: ListingInfo,
    item: ListedItem,
}

#[derive(Debug, Deserialize)]
struct ListingInfo {
    indexed: String,
    account: RawAccount,
    price: Option<Price>,
    /// Present when the listing can be bought at once (an instant buyout).
    fee: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct RawAccount {
    name: String,
    online: Option<RawOnline>,
}

#[derive(Debug, Deserialize)]
struct RawOnline {
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedItem {
    stack_size: Option<u32>,
    ilvl: Option<u32>,
    #[serde(default)]
    corrupted: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Price {
    pub amount: f64,
    /// The currency's trade tag (`"divine"`).
    pub currency: String,
}

/// A listing, with what the estimate and the panel need.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listing {
    pub id: String,
    pub price: Option<Price>,
    /// When it was listed (RFC 3339).
    pub indexed: String,
    pub account: String,
    pub online: Online,
    pub instant_buyout: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_level: Option<u32>,
    pub corrupted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Online {
    Offline,
    Online,
    Afk,
}

impl From<RawListing> for Listing {
    fn from(raw: RawListing) -> Self {
        let info = raw.listing;
        let online = match info.account.online {
            None => Online::Offline,
            Some(RawOnline {
                status: Some(status),
            }) if status == "afk" => Online::Afk,
            Some(_) => Online::Online,
        };
        Self {
            id: raw.id,
            price: info
                .price
                .filter(|price| price.amount.is_finite() && price.amount > 0.0),
            indexed: info.indexed,
            account: info.account.name,
            online,
            instant_buyout: info.fee.is_some(),
            stack_size: raw.item.stack_size,
            item_level: raw.item.ilvl,
            corrupted: raw.item.corrupted,
        }
    }
}

/// `POST /api/trade2/exchange/{league}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExchangeRequest {
    pub engine: &'static str,
    pub query: ExchangeQuery,
    pub sort: ExchangeSort,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExchangeQuery {
    pub status: OptionValue,
    /// Currencies the buyer pays with.
    pub have: Vec<String>,
    /// What the buyer wants: the item's trade tag.
    pub want: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExchangeSort {
    pub have: &'static str,
}

impl ExchangeRequest {
    pub fn new(have: Vec<String>, want: Vec<String>, minimum: Option<u32>) -> Self {
        Self {
            engine: "new",
            query: ExchangeQuery {
                status: OptionValue::new("online"),
                have,
                want,
                minimum,
            },
            sort: ExchangeSort { have: "asc" },
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct ExchangeResponse {
    pub id: String,
    pub total: u32,
    /// An object by listing id, in the site's order; the site sends `[]` when there is none.
    #[serde(default, deserialize_with = "map_or_empty_list")]
    pub result: Vec<RawExchangeListing>,
}

/// The listings in the site's order; `[]` when there is none.
fn map_or_empty_list<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<RawExchangeListing>, D::Error> {
    struct Listings;
    impl<'de> serde::de::Visitor<'de> for Listings {
        type Value = Vec<RawExchangeListing>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an object of listings or an empty list")
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut listings = Vec::new();
            while let Some((_, listing)) =
                map.next_entry::<serde::de::IgnoredAny, RawExchangeListing>()?
            {
                listings.push(listing);
            }
            Ok(listings)
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            match seq.next_element::<serde::de::IgnoredAny>()? {
                None => Ok(Vec::new()),
                Some(_) => Err(serde::de::Error::custom("listings as a non-empty list")),
            }
        }
    }
    deserializer.deserialize_any(Listings)
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawExchangeListing {
    listing: RawExchangeInfo,
}

#[derive(Debug, Deserialize)]
struct RawExchangeInfo {
    indexed: String,
    account: RawAccount,
    offers: Vec<RawOffer>,
}

#[derive(Debug, Deserialize)]
struct RawOffer {
    exchange: RawAmount,
    item: RawOfferItem,
}

#[derive(Debug, Deserialize)]
struct RawAmount {
    currency: String,
    amount: f64,
}

#[derive(Debug, Deserialize)]
struct RawOfferItem {
    amount: f64,
    stock: u32,
}

/// One seller's offer: `pays` of `currency` for `items` of the item, with `stock` in hand.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Offer {
    pub currency: String,
    pub pays: f64,
    pub items: f64,
    pub stock: u32,
    pub account: String,
    pub indexed: String,
}

impl RawExchangeListing {
    /// The offer, if the listing has exactly one and its amounts make sense.
    pub(crate) fn offer(self) -> Option<Offer> {
        let info = self.listing;
        let [offer] = <[RawOffer; 1]>::try_from(info.offers).ok()?;
        let valid = |n: f64| n.is_finite() && n > 0.0;
        (valid(offer.exchange.amount) && valid(offer.item.amount)).then_some(Offer {
            currency: offer.exchange.currency,
            pays: offer.exchange.amount,
            items: offer.item.amount,
            stock: offer.item.stock,
            account: info.account.name,
            indexed: info.indexed,
        })
    }
}

/// `GET /api/trade2/data/leagues`.
#[derive(Debug, Deserialize)]
pub(crate) struct LeaguesResponse {
    pub result: Vec<League>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct League {
    pub id: String,
    pub realm: Option<String>,
}

/// `{"error": {"code": …, "message": "…"}}`.
#[derive(Debug, Deserialize)]
pub(crate) struct ErrorBody {
    pub error: SiteError,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SiteError {
    #[serde(default)]
    pub code: u32,
    #[serde(default)]
    pub message: String,
}
