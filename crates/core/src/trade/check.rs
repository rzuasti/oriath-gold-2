// Ported from Exiled Exchange 2 renderer/src/web/price-check/trade/trade-api.ts @ a025aebe (MIT).
//! One search: the listings of its first page, more on request, grouped by seller.

use serde::Serialize;

use super::api::{ExchangeRequest, Listing, Offer, SearchRequest};
use super::client::{Client, ExchangeOutcome, FETCH_PAGE, TradeError};
use super::transport::{Session, Transport};

/// Offers kept per currency.
const SHOW_OFFERS: usize = 8;
/// Listings fetched at most.
const FETCH_LIMIT: usize = 100;
/// Fewer rows than this on the first page fetch the second.
const MIN_ROWS: usize = 5;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchOutcome {
    pub query_id: String,
    pub total: u32,
    pub inexact: bool,
    pub listings: Vec<Listing>,
    pub rows: Vec<Row>,
    /// Ids of the listings not fetched yet, cheapest first.
    pub rest: Vec<String>,
}

/// Listings of one seller at one price (or listed one after the other), as one row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// The first listing; for stackables its stack size is the row's total.
    pub listing: Listing,
    pub listed_times: u32,
}

/// Searches and fetches the first page of listings, and the second when the first says too little. Each request counts
/// against the site's limits: the rest wait for [`more`].
pub async fn search<T: Transport>(
    client: &Client<T>,
    league: &str,
    request: &SearchRequest,
) -> Result<SearchOutcome, TradeError> {
    let found = client.search(league, request).await?;
    let mut outcome = SearchOutcome {
        query_id: found.id,
        total: found.total,
        inexact: found.inexact,
        listings: Vec::new(),
        rows: Vec::new(),
        rest: found.result.into_iter().take(FETCH_LIMIT).collect(),
    };
    more(client, &mut outcome).await?;
    if outcome.rows.len() < MIN_ROWS {
        // The first page stands without the second.
        match more(client, &mut outcome).await {
            Ok(()) | Err(TradeError::RateLimited { .. }) => {}
            Err(error) => tracing::warn!(%error, "second page of listings not fetched"),
        }
    }
    Ok(outcome)
}

/// Fetches the next page of a search's listings; refused when it would wait too long. An error changes nothing.
pub async fn more<T: Transport>(
    client: &Client<T>,
    outcome: &mut SearchOutcome,
) -> Result<(), TradeError> {
    let page = &outcome.rest[..outcome.rest.len().min(FETCH_PAGE)];
    let listings = client.fetch(&outcome.query_id, page).await?;
    outcome.rest.drain(..page.len());
    outcome.listings.extend(listings);
    outcome.rows = group(&outcome.listings);
    Ok(())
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
    session: &Session,
    league: &str,
    request: &ExchangeRequest,
) -> Result<ExchangeResult, TradeError> {
    let outcome = client.exchange(session, league, request).await?;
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
                (Some(total), Some(size)) => *total = total.saturating_add(size),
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

    fn session() -> Session {
        Session::parse(&"a1".repeat(16)).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn exchange_offers_split_by_currency_cheapest_first() {
        let replay = recorded(Replay::default(), &fixture("exchange-artificers-orb"));
        let client = Client::new(replay, Limiter::new());
        let have = ["divine", "exalted", "chaos"].map(String::from).to_vec();
        let request = ExchangeRequest::new(have, vec!["artificers".into()], None);
        let result = exchange(&client, &session(), "Conquerors of Wraeclast", &request)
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
        let result = exchange(&client, &session(), "Standard", &request)
            .await
            .unwrap();
        assert_eq!(result.currencies.len(), 1);
        assert!(result.currencies[0].offers.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn one_page_is_enough_when_sellers_differ_and_more_come_on_request() {
        let mut replay = Replay::default();
        for name in [
            "search-rare-helmet",
            "fetch-rare-helmet-1",
            "fetch-rare-helmet-2",
        ] {
            replay = recorded(replay, &fixture(name));
        }
        let client = Client::new(replay, Limiter::new());
        let mut outcome = search(&client, "Conquerors of Wraeclast", &request())
            .await
            .unwrap();
        assert_eq!(outcome.listings.len(), 10);
        let left = outcome.rest.len();
        assert!(outcome.rows.iter().all(|r| r.listed_times == 1));
        more(&client, &mut outcome).await.unwrap();
        assert_eq!(outcome.listings.len(), 20);
        assert_eq!(outcome.rest.len(), left - 10);
        // The recorded pages have the same ten sellers.
        assert_eq!(outcome.rows.len(), 10);
        assert!(outcome.rows.iter().all(|r| r.listed_times == 2));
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

    /// A search that found 30 listings.
    fn thirty() -> Replay {
        let ids: Vec<String> = (0..30).map(|i| format!("\"l{i}\"")).collect();
        let body = format!(r#"{{"id":"q1","result":[{}],"total":30}}"#, ids.join(","));
        Replay::default().answer(200, &[], &body)
    }

    #[tokio::test(start_paused = true)]
    async fn too_few_rows_fetch_one_more_page() {
        let replay = thirty()
            .answer(200, &[], &one_seller(0..10))
            .answer(200, &[], &one_seller(10..20))
            .answer(200, &[], &one_seller(20..30));
        let client = Client::new(replay, Limiter::new());
        let mut outcome = search(&client, "Standard", &request()).await.unwrap();
        assert_eq!(outcome.listings.len(), 20);
        assert_eq!(outcome.rows.len(), 1);
        assert_eq!(outcome.rest.len(), 10);
        more(&client, &mut outcome).await.unwrap();
        assert_eq!(outcome.rows[0].listed_times, 30);
        assert!(outcome.rest.is_empty());
        // Nothing left: no request.
        more(&client, &mut outcome).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_second_page_keeps_the_first() {
        let first = || thirty().answer(200, &[], &one_seller(0..10));
        let rate_limited = first().answer(429, &[("retry-after", "10")], "{}");
        for replay in [rate_limited, first().fail()] {
            let client = Client::new(replay, Limiter::new());
            let outcome = search(&client, "Standard", &request()).await.unwrap();
            assert_eq!(outcome.listings.len(), 10);
            assert_eq!(outcome.rest.len(), 20);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_rate_limited_first_page_is_an_error() {
        let replay = thirty().answer(429, &[("retry-after", "600")], "");
        let client = Client::new(replay, Limiter::new());
        let error = search(&client, "Standard", &request()).await.unwrap_err();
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
        // Sizes come from the site: they never overflow.
        let mut huge = listing("a", 1.0);
        huge.stack_size = Some(u32::MAX);
        let rows = group(&[huge.clone(), huge]);
        assert_eq!(rows[0].listing.stack_size, Some(u32::MAX));
    }
}
