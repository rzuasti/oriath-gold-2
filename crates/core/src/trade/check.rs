// Ported from Exiled Exchange 2 renderer/src/web/price-check/trade/trade-api.ts @ a025aebe (MIT).
//! One search: the listings of its first pages, fetched until there are enough to price from, and grouped by seller.

use serde::Serialize;

use super::api::{ExchangeRequest, Listing, Offer, SearchRequest};
use super::client::{Client, ExchangeOutcome, FETCH_PAGE, SEARCH_WAIT_LIMIT, TradeError};
use super::transport::Transport;

/// Offers kept per currency.
const SHOW_OFFERS: usize = 8;
/// Listings fetched at most.
const FETCH_LIMIT: usize = 100;
/// Fetching goes on while fewer rows than this were listed at most twice…
const MIN_NOT_GROUPED: usize = 7;
/// …or fewer rows than this were found.
const MIN_GROUPED: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchOutcome {
    pub query_id: String,
    pub total: u32,
    pub inexact: bool,
    /// A page would have waited too long for the rate limits: the rest were not fetched.
    pub partial: bool,
    pub listings: Vec<Listing>,
    pub rows: Vec<Row>,
}

/// Listings of one seller at one price (or listed one after the other), as one row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// The first listing; for stackables its stack size is the row's total.
    pub listing: Listing,
    pub listed_times: u32,
}

/// Searches and fetches listings: the first two pages at once, then a page at a time while too few rows came back.
pub async fn search<T: Transport>(
    client: &Client<T>,
    league: &str,
    request: &SearchRequest,
) -> Result<SearchOutcome, TradeError> {
    let found = client.search(league, request).await?;
    let ids: Vec<String> = found.result.iter().take(FETCH_LIMIT).cloned().collect();
    let mut pages = ids.chunks(FETCH_PAGE);
    let query_id = found.id.as_str();

    let mut listings = Vec::new();
    let mut partial = false;
    let (first, second) = tokio::join!(
        fetch(client, query_id, pages.next()),
        fetch(client, query_id, pages.next())
    );
    // Without the cheapest listings there is nothing to show.
    listings.extend(first?);
    match second {
        Ok(page) => listings.extend(page),
        Err(TradeError::RateLimited { .. }) => partial = true,
        Err(error) => return Err(error),
    }
    while !partial && needs_more(&group(&listings)) {
        let Some(page) = pages.next() else { break };
        match fetch(client, query_id, Some(page)).await {
            Ok(page) => listings.extend(page),
            // A page that would wait too long ends the search with what it has.
            Err(TradeError::RateLimited { .. }) => partial = true,
            Err(error) => return Err(error),
        }
    }
    Ok(SearchOutcome {
        query_id: found.id.clone(),
        total: found.total,
        inexact: found.inexact,
        partial,
        rows: group(&listings),
        listings,
    })
}

/// A page of listings, refused when it would wait too long; no page, no listings.
async fn fetch<T: Transport>(
    client: &Client<T>,
    query_id: &str,
    page: Option<&[String]>,
) -> Result<Vec<Listing>, TradeError> {
    match page {
        Some(ids) => client.fetch(query_id, ids, Some(SEARCH_WAIT_LIMIT)).await,
        None => Ok(Vec::new()),
    }
}

/// The offers of an exchange, by the currency they ask.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExchangeResult {
    pub query_id: String,
    pub total: u32,
    pub currencies: Vec<CurrencyOffers>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CurrencyOffers {
    pub currency: String,
    /// A best guess: the site counts all currencies together.
    pub total: u32,
    /// The cheapest per item first.
    pub offers: Vec<Offer>,
}

/// Asks the exchange and splits its offers by the currency they ask, in the order of the request's `have`.
pub async fn exchange<T: Transport>(
    client: &Client<T>,
    league: &str,
    request: &ExchangeRequest,
) -> Result<ExchangeResult, TradeError> {
    let outcome = client.exchange(league, request).await?;
    Ok(split(&request.query.have, outcome))
}

fn split(have: &[String], outcome: ExchangeOutcome) -> ExchangeResult {
    let all = outcome.offers.len() as u32;
    let currencies = have
        .iter()
        .map(|currency| {
            let mut offers: Vec<Offer> = outcome
                .offers
                .iter()
                .filter(|o| o.currency == *currency)
                .cloned()
                .collect();
            let count = offers.len() as u32;
            offers.sort_by(|a, b| (a.pays / a.items).total_cmp(&(b.pays / b.items)));
            offers.truncate(SHOW_OFFERS);
            // The divine offers are all there when the others alone fill a page, or the site sent every listing.
            let others = all - count;
            let complete = currency == "divine"
                && count < all
                && (others as usize >= SHOW_OFFERS || outcome.total as usize <= FETCH_LIMIT);
            CurrencyOffers {
                currency: currency.clone(),
                total: if complete {
                    count
                } else {
                    outcome.total.saturating_sub(others)
                },
                offers,
            }
        })
        .collect();
    ExchangeResult {
        query_id: outcome.query_id,
        total: outcome.total,
        currencies,
    }
}

fn needs_more(rows: &[Row]) -> bool {
    let not_grouped = rows.iter().filter(|r| r.listed_times <= 2).count();
    not_grouped < MIN_NOT_GROUPED || rows.len() < MIN_GROUPED
}

/// A listing joins a row of the same seller at the same price, or of the same seller among the last two rows.
pub fn group(listings: &[Listing]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for listing in listings {
        let len = rows.len();
        let joined = rows.iter_mut().enumerate().find(|(i, row)| {
            row.listing.account == listing.account
                && (row.listing.price == listing.price || len - i <= 2)
        });
        match joined {
            Some((_, row)) => match (&mut row.listing.stack_size, listing.stack_size) {
                (Some(total), Some(size)) => *total += size,
                _ => row.listed_times += 1,
            },
            None => rows.push(Row {
                listing: listing.clone(),
                listed_times: 1,
            }),
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trade::api::{Filters, Online, OptionValue, Price, Query, Sort, StatGroup};
    use crate::trade::limiter::Limiter;
    use crate::trade::replay::{Replay, recorded};

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("tests/fixtures/trade/recorded/{name}.json")).unwrap()
    }

    fn request() -> SearchRequest {
        SearchRequest {
            query: Query {
                status: OptionValue::new("securable"),
                name: None,
                item_type: Some("Kamasan Tiara".into()),
                stats: vec![StatGroup::and()],
                filters: Filters::default(),
            },
            sort: Sort::default(),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn exchange_offers_split_by_currency_cheapest_first() {
        let replay = recorded(Replay::default(), &fixture("exchange-artificers-orb"));
        let client = Client::new(replay, Limiter::new());
        let have = ["divine", "exalted", "chaos"].map(String::from).to_vec();
        let request = ExchangeRequest::new(have, vec!["artificers".into()], None);
        let result = exchange(&client, "Conquerors of Wraeclast", &request)
            .await
            .unwrap();
        assert_eq!(result.total, 85);
        let summary: Vec<_> = result
            .currencies
            .iter()
            .map(|c| (c.currency.as_str(), c.total, c.offers.len()))
            .collect();
        // 80 single offers: 32 divine, 25 exalted, 23 chaos. The divine count is exact (the rest fill a page);
        // the others are the site's total less the other currencies.
        assert_eq!(
            summary,
            [("divine", 32, 8), ("exalted", 30, 8), ("chaos", 28, 8)]
        );
        for currency in &result.currencies {
            let prices: Vec<f64> = currency.offers.iter().map(|o| o.pays / o.items).collect();
            assert!(prices.is_sorted(), "{prices:?}");
            assert!(
                currency
                    .offers
                    .iter()
                    .all(|o| o.currency == currency.currency)
            );
        }
        assert_eq!(
            result.currencies[1].offers[0].pays / result.currencies[1].offers[0].items,
            3.0
        );
    }

    #[tokio::test(start_paused = true)]
    async fn an_exchange_without_offers_has_empty_currencies() {
        let replay = recorded(Replay::default(), &fixture("exchange-none"));
        let client = Client::new(replay, Limiter::new());
        let request = ExchangeRequest::new(vec!["divine".into()], vec!["artificers".into()], None);
        let result = exchange(&client, "Standard", &request).await.unwrap();
        assert_eq!(result.currencies.len(), 1);
        assert!(result.currencies[0].offers.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn two_pages_are_enough_when_every_seller_differs() {
        let mut replay = Replay::default();
        for name in [
            "search-rare-helmet",
            "fetch-rare-helmet-1",
            "fetch-rare-helmet-2",
        ] {
            replay = recorded(replay, &fixture(name));
        }
        let client = Client::new(replay, Limiter::new());
        let outcome = search(&client, "Conquerors of Wraeclast", &request())
            .await
            .unwrap();
        assert_eq!(outcome.listings.len(), 20);
        assert!(!outcome.partial);
        assert!(outcome.rows.len() >= MIN_GROUPED);
    }

    /// A fetch answer of these listing ids, all from one seller at one price.
    fn one_seller(ids: std::ops::Range<u32>) -> String {
        let listings: Vec<String> = ids
            .map(|i| {
                format!(
                    r#"{{"id":"l{i}","listing":{{"indexed":"2026-12-27T00:00:00Z","account":{{"name":"A#1"}},"price":{{"amount":1,"currency":"exalted"}}}},"item":{{}}}}"#
                )
            })
            .collect();
        format!(r#"{{"result":[{}]}}"#, listings.join(","))
    }

    #[tokio::test(start_paused = true)]
    async fn too_few_rows_fetch_another_page() {
        let ids: Vec<String> = (0..30).map(|i| format!("\"l{i}\"")).collect();
        let replay = Replay::default()
            .answer(
                200,
                &[],
                &format!(r#"{{"id":"q1","result":[{}],"total":30}}"#, ids.join(",")),
            )
            .answer(200, &[], &one_seller(0..10))
            .answer(200, &[], &one_seller(10..20))
            .answer(200, &[], &one_seller(20..30));
        let client = Client::new(replay, Limiter::new());
        let outcome = search(&client, "Standard", &request()).await.unwrap();
        assert_eq!(outcome.listings.len(), 30);
        assert_eq!(outcome.rows.len(), 1);
        assert_eq!(outcome.rows[0].listed_times, 30);
        assert!(!outcome.partial);
    }

    #[tokio::test(start_paused = true)]
    async fn a_rate_limited_page_ends_the_search_with_what_it_has() {
        let replay = recorded(Replay::default(), &fixture("search-rare-helmet"));
        let replay = recorded(replay, &fixture("fetch-rare-helmet-1"));
        let replay = replay.answer(429, &[("retry-after", "10")], "{}");
        let client = Client::new(replay, Limiter::new());
        let outcome = search(&client, "Conquerors of Wraeclast", &request())
            .await
            .unwrap();
        assert_eq!(outcome.listings.len(), 10);
        assert!(outcome.partial);
    }

    #[tokio::test(start_paused = true)]
    async fn a_rate_limited_first_page_is_an_error() {
        let replay = recorded(Replay::default(), &fixture("search-rare-helmet"));
        let limited = [("retry-after", "600")];
        let replay = replay.answer(429, &limited, "").answer(429, &limited, "");
        let client = Client::new(replay, Limiter::new());
        let error = search(&client, "Conquerors of Wraeclast", &request())
            .await
            .unwrap_err();
        assert!(matches!(error, TradeError::RateLimited { .. }));
    }

    fn listing(account: &str, amount: f64) -> Listing {
        Listing {
            id: format!("{account}-{amount}"),
            price: Some(Price {
                amount,
                currency: "exalted".into(),
            }),
            indexed: String::new(),
            account: account.into(),
            online: Online::Online,
            instant_buyout: true,
            stack_size: None,
            item_level: None,
            corrupted: false,
        }
    }

    #[test]
    fn a_seller_at_one_price_is_one_row() {
        let rows = group(&[
            listing("a", 1.0),
            listing("b", 2.0),
            listing("c", 3.0),
            listing("a", 1.0),
        ]);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].listed_times, 2);
    }

    #[test]
    fn a_seller_listed_one_after_the_other_is_one_row() {
        let rows = group(&[
            listing("a", 1.0),
            listing("b", 2.0),
            listing("b", 3.0),
            listing("a", 4.0),
        ]);
        // "b" at 3 joins the last row; "a" at 4 is two rows back.
        assert_eq!(
            rows.iter().map(|r| r.listed_times).collect::<Vec<_>>(),
            [2, 2]
        );
    }

    #[test]
    fn stacks_add_up() {
        let mut a = listing("a", 1.0);
        a.stack_size = Some(10);
        let mut b = a.clone();
        b.stack_size = Some(5);
        let rows = group(&[a, b]);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].listing.stack_size, rows[0].listed_times),
            (Some(15), 1)
        );
    }

    #[test]
    fn ten_rows_of_different_sellers_are_enough() {
        let listings: Vec<_> = (0..10).map(|i| listing(&i.to_string(), 1.0)).collect();
        assert!(!needs_more(&group(&listings)));
        assert!(needs_more(&group(&listings[..9])));
    }
}
