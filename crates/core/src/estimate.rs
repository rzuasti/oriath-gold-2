// Ported from Kalandra renderer/src/web/price-check/trade/suggested-price.ts @ 32381f70 (AGPL-3.0).
//! An estimated value, its range and how reliable it is, from the listings of a trade search.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::trade::api::Listing;

/// A listing that is not instant buyout and costs less than this share of the median is likely price fixing.
const PRICE_FIXING_SHARE: f64 = 0.4;
const MIN_SELLERS: usize = 3;
/// For a quick sale, up to this many of the cheapest asks are outliers when below this share of the next one.
const MAX_OUTLIERS: usize = 2;
const OUTLIER_SHARE: f64 = 0.5;
/// An ask up for this long did not sell at its price: a quick sale asks this share of it.
const STALE: Duration = Duration::from_secs(24 * 60 * 60);
const UNDERCUT_SHARE: f64 = 0.75;
/// A search that matches more listings than this is broad: its cheapest are often worse items.
const BROAD_SEARCH: u32 = 1000;
const HOUR: f64 = 3600.0;
/// Shares of the asks' weight, from the cheapest on: the start of the range, the price, the end of the range.
const LOW_SHARE: f64 = 0.1;
const PRICE_SHARE: f64 = 0.25;
const HIGH_SHARE: f64 = 0.5;

/// One listing as the estimate sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask<'a> {
    /// Finite and above 0.
    pub divines: f64,
    pub account: &'a str,
    pub instant_buyout: bool,
    /// Zero when the listing time cannot be read.
    pub age: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reliability {
    High,
    Medium,
    Low,
}

/// Prices in divines.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Estimate {
    pub price: f64,
    pub low: f64,
    pub high: f64,
    pub reliability: Reliability,
    /// Sellers counted, one ask each.
    pub sellers: u32,
    /// Sellers left out as likely price fixing.
    pub left_out: u32,
}

/// The asks of fetched listings. `divines_per` gives the divines per unit of a currency trade tag; listings without
/// a price in divines are left out.
pub fn asks<'a>(
    listings: &'a [Listing],
    divines_per: impl Fn(&str) -> Option<f64>,
    now: SystemTime,
) -> Vec<Ask<'a>> {
    listings
        .iter()
        .filter_map(|listing| {
            let price = listing.price.as_ref()?;
            if price.amount <= 0.0 {
                return None;
            }
            let divines = price.amount * divines_per(&price.currency)?;
            if !divines.is_finite() || divines <= 0.0 {
                return None;
            }
            let age = listed_at(&listing.indexed)
                .and_then(|listed| now.duration_since(listed).ok())
                .unwrap_or(Duration::ZERO);
            Some(Ask {
                divines,
                account: &listing.account,
                instant_buyout: listing.instant_buyout,
                age,
            })
        })
        .collect()
}

/// The price a quarter of the sellers, by weight, ask as much as or less; `None` for fewer than three sellers after
/// the cleaning. An older ask weighs more: no one bought at its price. `matched` is how many listings the search
/// found.
pub fn estimate(asks: &[Ask], matched: u32) -> Option<Estimate> {
    let sellers = cheapest_per_seller(asks.iter());
    let median = sellers.get(sellers.len() / 2).map_or(0.0, |a| a.divines);
    let kept: Vec<&Ask> = sellers
        .iter()
        .copied()
        .filter(|a| a.instant_buyout || a.divines >= median * PRICE_FIXING_SHARE)
        .collect();
    if kept.len() < MIN_SELLERS {
        return None;
    }

    let weights = weights(&kept);
    let total: f64 = weights.iter().sum();
    let price_at = |share: f64| {
        let mut sum = 0.0;
        let at = weights
            .iter()
            .position(|w| {
                sum += w;
                sum >= total * share
            })
            .unwrap_or(0);
        kept[at].divines
    };
    // Never the cheapest seller alone.
    let price = price_at(PRICE_SHARE).max(kept[1].divines);
    let low = price_at(LOW_SHARE).min(price);
    let high = price_at(HIGH_SHARE).max(price);
    Some(Estimate {
        price,
        low,
        high,
        reliability: reliability(kept.len(), high / low, matched),
        sellers: kept.len() as u32,
        left_out: (sellers.len() - kept.len()) as u32,
    })
}

/// The price to sell at within a day: the cheapest instant buyout, without one or two far below the rest, and less
/// than that when it has been up for a day. `None` for fewer than three sellers.
pub fn quick_sale(asks: &[Ask]) -> Option<f64> {
    let sellers = cheapest_per_seller(asks.iter().filter(|a| a.instant_buyout));
    if sellers.len() < MIN_SELLERS {
        return None;
    }
    // Two sellers at least must agree on what is left.
    let most = MAX_OUTLIERS.min(sellers.len() - 2);
    let outliers = (1..=most)
        .rev()
        .find(|&n| sellers[n - 1].divines < sellers[n].divines * OUTLIER_SHARE)
        .unwrap_or(0);
    let price = sellers[outliers].divines;
    let stale = sellers[outliers..]
        .iter()
        .any(|a| a.divines == price && a.age >= STALE);
    Some(if stale { price * UNDERCUT_SHARE } else { price })
}

/// Each seller once, at the cheapest ask (the first seen on a tie), the cheapest first.
fn cheapest_per_seller<'a, 'b>(asks: impl Iterator<Item = &'b Ask<'a>>) -> Vec<&'b Ask<'a>>
where
    'a: 'b,
{
    let mut cheapest: HashMap<&str, usize> = HashMap::new();
    let mut sellers: Vec<&Ask> = Vec::new();
    for ask in asks {
        match cheapest.get(ask.account) {
            Some(&i) if sellers[i].divines <= ask.divines => {}
            Some(&i) => sellers[i] = ask,
            None => {
                cheapest.insert(ask.account, sellers.len());
                sellers.push(ask);
            }
        }
    }
    sellers.sort_by(|a, b| a.divines.total_cmp(&b.divines));
    sellers
}

/// Each ask's weight: half at the typical age of these asks (between 15 minutes and 12 hours), near 1 when much
/// older. Equal weights when every age is zero.
fn weights(asks: &[&Ask]) -> Vec<f64> {
    let mut ages: Vec<f64> = asks.iter().map(|a| a.age.as_secs_f64()).collect();
    ages.sort_by(f64::total_cmp);
    let half = ages[ages.len() / 2].clamp(HOUR / 4.0, 12.0 * HOUR);
    let weights: Vec<f64> = asks
        .iter()
        .map(|a| {
            let age = a.age.as_secs_f64();
            age / (age + half)
        })
        .collect();
    if weights.iter().all(|w| *w == 0.0) {
        return vec![1.0; asks.len()];
    }
    weights
}

/// The limits come from a simulated market, where the number of sellers counts far more than how close they are.
fn reliability(sellers: usize, spread: f64, matched: u32) -> Reliability {
    if sellers >= 15 && spread <= 1.25 && matched <= BROAD_SEARCH {
        Reliability::High
    } else if sellers >= 8 && spread <= 3.0 {
        Reliability::Medium
    } else {
        Reliability::Low
    }
}

/// The trade site's listing time, `2026-12-27T02:02:06Z`; `None` for any other form.
pub fn listed_at(text: &str) -> Option<SystemTime> {
    let b = text.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let digits = text.get(range)?;
        digits
            .bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let seconds = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    Some(UNIX_EPOCH + Duration::from_secs(u64::try_from(seconds).ok()?))
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra renderer/specs/web/price-check/trade/suggested-price.test.ts @ 32381f70 (AGPL-3.0).
    use super::*;
    use crate::trade::api::{Online, Price};

    fn hours(h: f64) -> Duration {
        Duration::from_secs_f64(h * HOUR)
    }

    /// An instant buyout ask that has been up for a day.
    fn ask(divines: f64, account: &str) -> Ask<'_> {
        Ask {
            divines,
            account,
            instant_buyout: true,
            age: hours(24.0),
        }
    }

    const NAMES: [&str; 25] = [
        "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "s12", "s13",
        "s14", "s15", "s16", "s17", "s18", "s19", "s20", "s21", "s22", "s23", "s24",
    ];

    /// One ask per price, each from its own seller.
    fn sellers(prices: &[f64]) -> Vec<Ask<'static>> {
        prices.iter().zip(NAMES).map(|(p, n)| ask(*p, n)).collect()
    }

    /// One ask per price and age in hours, each from its own seller.
    fn aged(asks: &[(f64, f64)]) -> Vec<Ask<'static>> {
        asks.iter()
            .zip(NAMES)
            .map(|((p, h), n)| Ask {
                age: hours(*h),
                ..ask(*p, n)
            })
            .collect()
    }

    /// The cheapest listings of a real amulet.
    fn amulet() -> Vec<Ask<'static>> {
        aged(&[
            (9.0, 5.0),
            (20.0, 1.0),
            (20.0, 0.6),
            (22.0, 0.2),
            (30.0, 10.0),
            (35.0, 4.0),
            (35.0, 12.0),
            (40.0, 9.0),
            (40.0, 5.0),
            (42.0, 0.3),
            (44.0, 1.0),
            (45.0, 6.0),
            (49.0, 8.0),
            (49.0, 19.0),
            (50.0, 4.0),
            (50.0, 11.0),
            (55.0, 24.0),
            (60.0, 4.0),
        ])
    }

    fn with_names<'a>(mut asks: Vec<Ask<'a>>, names: &[&'a str]) -> Vec<Ask<'a>> {
        for (ask, name) in asks.iter_mut().zip(names) {
            ask.account = name;
        }
        asks
    }

    fn price(asks: &[Ask]) -> Option<f64> {
        estimate(asks, asks.len() as u32).map(|e| e.price)
    }

    fn listing(amount: f64, currency: &str, indexed: &str) -> Listing {
        Listing {
            id: String::new(),
            price: Some(Price {
                amount,
                currency: currency.into(),
            }),
            indexed: indexed.into(),
            account: "seller".into(),
            online: Online::Online,
            instant_buyout: true,
            stack_size: None,
            item_level: None,
            corrupted: false,
        }
    }

    #[test]
    fn a_quick_sale_asks_the_lowest_price_that_is_no_outlier() {
        for (prices, expected) in [
            // The low end, not the middle.
            (&[3.0, 3.0, 3.0, 4.0, 5.0, 10.0][..], Some(3.0)),
            (&[3.0, 4.0, 5.0, 5.0, 9.0], Some(3.0)),
            // One or two far below the rest are left out.
            (&[1.0, 5.0, 5.0, 6.0], Some(5.0)),
            (&[1.0, 1.0, 5.0, 5.0, 6.0], Some(5.0)),
            (&[1.0, 4.0, 10.0, 11.0], Some(10.0)),
            // Three are the market.
            (&[1.0, 1.0, 1.0, 5.0, 5.0, 6.0], Some(1.0)),
            // At half the next price it is still an offer to compete with.
            (&[1.0, 2.0, 2.0, 2.0], Some(1.0)),
            // A lone expensive seller sets no price.
            (&[1.0, 1.0, 20.0], Some(1.0)),
            (&[1.0, 2.0], None),
            (&[], None),
        ] {
            let fresh: Vec<(f64, f64)> = prices.iter().map(|p| (*p, 1.0)).collect();
            assert_eq!(quick_sale(&aged(&fresh)), expected, "{prices:?}");
        }
    }

    #[test]
    fn a_quick_sale_undercuts_a_price_nobody_paid_for_a_day() {
        let price = |asks: &[(f64, f64)]| quick_sale(&aged(asks));
        assert_eq!(price(&[(4.0, 24.0), (5.0, 1.0), (6.0, 1.0)]), Some(3.0));
        assert_eq!(price(&[(4.0, 23.9), (5.0, 90.0), (6.0, 90.0)]), Some(4.0));
        // One of the sellers at that price is enough.
        assert_eq!(price(&[(4.0, 1.0), (4.0, 30.0), (6.0, 1.0)]), Some(3.0));
        // An outlier's age says nothing.
        assert_eq!(price(&[(1.0, 90.0), (4.0, 1.0), (5.0, 1.0)]), Some(4.0));
    }

    #[test]
    fn a_quick_sale_counts_instant_buyouts_and_each_seller_once() {
        let fresh = |prices: &[f64]| aged(&prices.iter().map(|p| (*p, 1.0)).collect::<Vec<_>>());
        let mut in_person = fresh(&[2.0, 5.0, 5.0, 6.0]);
        in_person[0].instant_buyout = false;
        assert_eq!(quick_sale(&in_person), Some(5.0));
        // Three cheap listings of one seller are one outlier.
        let one_seller = with_names(
            fresh(&[1.0, 1.0, 1.0, 5.0, 5.0, 6.0]),
            &["a", "a", "a", "b", "c", "d"],
        );
        assert_eq!(quick_sale(&one_seller), Some(5.0));
    }

    #[test]
    fn asks_are_in_divines_by_the_rate_of_their_currency() {
        let now = listed_at("2026-12-23T12:00:00Z").unwrap();
        let rate = |tag: &str| match tag {
            "divine" => Some(1.0),
            "alch" => Some(0.25),
            _ => None,
        };
        let listings = [
            listing(4.0, "alch", "2026-12-23T10:00:00Z"),
            listing(3.0, "divine", "2026-12-23T12:00:00Z"),
            listing(2.0, "vaal", "2026-12-23T12:00:00Z"),
            listing(0.0, "alch", "2026-12-23T12:00:00Z"),
            Listing {
                price: None,
                ..listing(1.0, "divine", "")
            },
        ];
        let asks = asks(&listings, rate, now);
        let found: Vec<(f64, Duration)> = asks.iter().map(|a| (a.divines, a.age)).collect();
        assert_eq!(found, [(1.0, hours(2.0)), (3.0, Duration::ZERO)]);
    }

    #[test]
    fn a_listing_time_that_cannot_be_read_or_is_ahead_counts_as_new() {
        let now = listed_at("2026-12-23T12:00:00Z").unwrap();
        for indexed in [
            "",
            "yesterday",
            "2026-12-23 10:00:00Z",
            "2026-13-23T10:00:00Z",
            "2026-12-23T13:00:00Z",
        ] {
            let listings = [listing(1.0, "divine", indexed)];
            assert_eq!(
                asks(&listings, |_| Some(1.0), now)[0].age,
                Duration::ZERO,
                "{indexed}"
            );
        }
        assert_eq!(
            listed_at("1970-01-02T00:00:01Z"),
            Some(UNIX_EPOCH + Duration::from_secs(86_401))
        );
    }

    #[test]
    fn takes_the_25_percent_point_of_sellers_with_the_same_age_in_a_range_from_10_to_50_percent() {
        let prices: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(
            estimate(&sellers(&prices), 20),
            Some(Estimate {
                price: 5.0,
                low: 2.0,
                high: 10.0,
                reliability: Reliability::Low,
                sellers: 20,
                left_out: 0,
            })
        );
    }

    #[test]
    fn gives_a_new_listing_little_weight_so_desperate_sellers_do_not_set_the_price() {
        let amulet = amulet();
        let e = estimate(&amulet, 18).unwrap();
        assert_eq!(
            (e.price, e.low, e.high, e.reliability),
            (35.0, 30.0, 45.0, Reliability::Medium)
        );
        let desperate = with_names(
            aged(&[(10.0, 1.0), (11.0, 2.0), (12.0, 0.5)]),
            &["desperate-10", "desperate-11", "desperate-12"],
        );
        assert_eq!(price(&[desperate, amulet].concat()), Some(35.0));
    }

    #[test]
    fn lowers_the_price_for_cheap_listings_that_no_one_bought() {
        let unsold = with_names(
            aged(&[(10.0, 72.0), (11.0, 72.0), (12.0, 72.0)]),
            &["unsold-10", "unsold-11", "unsold-12"],
        );
        assert!(price(&[unsold, amulet()].concat()).unwrap() < 25.0);
    }

    #[test]
    fn compares_the_ages_with_those_of_the_same_item() {
        let sold_within_hours = aged(&[(10.0, 0.5), (10.0, 0.5), (11.0, 1.0), (30.0, 10.0)]);
        assert_eq!(price(&sold_within_hours), Some(10.0));
    }

    #[test]
    fn counts_an_age_from_days_on_much_like_one_of_12_hours() {
        let old = aged(&[
            (10.0, 60.0),
            (11.0, 60.0),
            (20.0, 2000.0),
            (20.0, 2000.0),
            (20.0, 2000.0),
        ]);
        assert_eq!(price(&old), Some(11.0));
    }

    #[test]
    fn never_takes_the_cheapest_seller_alone() {
        let e = estimate(&aged(&[(1.0, 90.0), (10.0, 1.0), (12.0, 1.0)]), 3).unwrap();
        assert_eq!((e.price, e.low), (10.0, 1.0));
    }

    #[test]
    fn counts_an_ask_of_age_zero_as_new() {
        let unknown = Ask {
            age: Duration::ZERO,
            ..ask(1.0, "unknown")
        };
        let e = estimate(&[vec![unknown], sellers(&[10.0, 10.0, 10.0])].concat(), 4).unwrap();
        assert_eq!((e.price, e.low, e.sellers), (10.0, 10.0, 4));
    }

    #[test]
    fn weighs_every_ask_alike_when_all_are_new() {
        let prices: Vec<f64> = (1..=20).map(f64::from).collect();
        let new: Vec<Ask> = sellers(&prices)
            .into_iter()
            .map(|a| Ask {
                age: Duration::ZERO,
                ..a
            })
            .collect();
        // Kalandra's weights are all 0 here, which gives the second cheapest, 2, with a range of 1 to 2.
        let e = estimate(&new, 20).unwrap();
        assert_eq!((e.price, e.low, e.high), (5.0, 2.0, 10.0));
    }

    #[test]
    fn counts_each_seller_once_at_the_seller_s_cheapest_listing() {
        let asks = [
            ask(5.0, "many"),
            ask(2.0, "many"),
            ask(9.0, "many"),
            ask(4.0, "other"),
            ask(6.0, "third"),
        ];
        let e = estimate(&asks, 5).unwrap();
        assert_eq!((e.price, e.low, e.high, e.sellers), (4.0, 2.0, 4.0, 3));
    }

    #[test]
    fn leaves_out_a_cheap_listing_that_is_not_instant_buyout_but_keeps_a_cheap_instant_one() {
        let fixer = Ask {
            instant_buyout: false,
            ..ask(3.9, "fixer")
        };
        let at_limit = Ask {
            divines: 4.0,
            ..fixer.clone()
        };
        let instant = ask(3.9, "instant");
        let rest = sellers(&[10.0, 10.0, 10.0, 10.0]);

        let e = estimate(&[vec![fixer], rest.clone()].concat(), 5).unwrap();
        assert_eq!((e.low, e.sellers, e.left_out), (10.0, 4, 1));
        let e = estimate(&[vec![at_limit], rest.clone()].concat(), 5).unwrap();
        assert_eq!(e.left_out, 0);
        let e = estimate(&[vec![instant], rest].concat(), 5).unwrap();
        assert_eq!((e.low, e.sellers, e.left_out), (3.9, 5, 0));
    }

    #[test]
    fn has_no_estimate_for_fewer_than_three_sellers() {
        assert_eq!(estimate(&[], 0), None);
        assert_eq!(estimate(&[ask(3.0, "only"), ask(4.0, "only")], 2), None);
        assert_eq!(estimate(&sellers(&[1.0, 2.0]), 2), None);
        let fixer = Ask {
            instant_buyout: false,
            ..ask(1.0, "fixer")
        };
        assert_eq!(
            estimate(&[vec![fixer], sellers(&[10.0, 10.0])].concat(), 3),
            None
        );
    }

    #[test]
    fn rates_the_reliability_from_the_number_of_sellers_and_the_range() {
        let rate = |count: usize, high: f64| {
            let prices: Vec<f64> = (0..count)
                .map(|i| {
                    if i < count.div_ceil(2) - 1 {
                        10.0
                    } else {
                        high
                    }
                })
                .collect();
            estimate(&sellers(&prices), count as u32).map(|e| e.reliability)
        };
        use Reliability::*;
        assert_eq!(
            [rate(15, 12.5), rate(15, 12.6), rate(14, 12.5)],
            [Some(High), Some(Medium), Some(Medium)]
        );
        assert_eq!(
            [rate(8, 30.0), rate(8, 30.1), rate(7, 10.0)],
            [Some(Medium), Some(Low), Some(Low)]
        );
    }

    #[test]
    fn is_at_most_medium_reliable_when_the_search_matched_more_than_1000_listings() {
        let same = sellers(&[10.0; 20]);
        let rate = |matched| estimate(&same, matched).map(|e| e.reliability);
        assert_eq!(
            [rate(1000), rate(1001), rate(10000)],
            [
                Some(Reliability::High),
                Some(Reliability::Medium),
                Some(Reliability::Medium)
            ]
        );
        assert_eq!(
            estimate(&sellers(&[10.0, 10.0, 10.0]), 10000).map(|e| e.reliability),
            Some(Reliability::Low)
        );
    }
}
