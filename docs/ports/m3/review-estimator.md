# M3 review before: estimator

Review before ([porting process](../../plan.md#porting-process), step 2) and scope inventory (step 3) for the M3 unit
"Estimator" (`og-core::estimate`). Input for the design (step 4). No Rust code.

- Upstream: Kalandra `32381f70` (AGPL-3.0; in scope by decisions 5 and 26).
- Scope: [port-scope](../../port-scope.md) rows "Estimator" (port) and "Estimate text" (defer, M4).
- Paths: under `kalandra/renderer/`; `trade/` = `src/web/price-check/trade/`. Line refs `sp.ts:N` =
  `trade/suggested-price.ts`, `sp.test.ts:N` = `specs/web/price-check/trade/suggested-price.test.ts`.
- Date: 2026-12-26.

## 1. Files read

| File | Lines | Read |
| --- | --- | --- |
| `trade/suggested-price.ts` | 180 | all (130 in scope; `suggestedPriceText` 130–169 and `RELIABILITY_TEXT` 20–28 deferred) |
| `specs/web/price-check/trade/suggested-price.test.ts` | 242 | all (16 cases) |
| `trade/SuggestedPrice.vue` | 87 | all (panel caller) |
| `trade/TradeListing.vue` | 348 | 1–30, 150–200 (what feeds the estimator) |
| `trade/trade-api.ts` | 134 | 17–50 (`groupedResults`) |
| `trade/pathofexile-trade.ts` | 1,838 | 1125–1225 (`requestResults`: `priceDivines`, `isMine`, `listedAt`) |
| `trends/getDetailsId.ts` | 158 | 1–16 (`getCurrencyDetailsId`: trade tag to price entry) |
| `src/web/background/Prices.ts` | 565 | 130–145, 249–258 (`xchgRate`, `findPriceByQuery`) |
| `src/web/stash-prices/price-item.ts` | — | 120–170 (second caller; stash pricing is out of scope) |

Rust consumers read: `crates/core/src/trade/check.rs` (385), `crates/core/src/trade/api.rs` (527),
`crates/app/src/check.rs` (264), `crates/core/src/estimate.rs` (1, stub).

### How Kalandra calls it

- Panel: `SuggestedPrice.vue:72` `suggestPrice(props.listings, props.matched)`, with `listings` = the grouped rows
  (`TradeListing.vue:20,189`, `trade-api.ts:23-49`) and `matched` = the search's `total` (`TradeListing.vue:21`).
- Shown only for items without a stack size (`TradeListing.vue:19`) and only when the price file gave a core-currency
  rate (`SuggestedPrice.vue:2`, `v-if="enabled && xchgRate"`).
- Never called for exchange (bulk) offers: no call in `pathofexile-bulk.ts` or the bulk views.
- Each listing's `priceDivines` = `inDivines(listing.price, findPriceByQuery(getCurrencyDetailsId(currency)))`
  (`pathofexile-trade.ts:1205`): trade tag → item ref (`TRADE_TAG_TO_REF`) → price-file entry → `primaryValue`
  (divines per unit). Unknown tag → no entry → `undefined` → listing skipped.
- `isMine` = account equals the configured account name (`pathofexile-trade.ts:1207`); `isInstantBuyout` =
  `listing.fee != null` (`:1208`); `listedAt` = `Date.parse(listing.indexed)` (`:1194`).
- Rates needed from the price client: divines per unit for each currency trade tag that appears in listings
  (`divine` is 1 without a lookup, `sp.ts:57`).

## 2. Review before

Verdicts: **carry**, **drop**, **change** (carry the behaviour, change the shape).

### Security (listing prices, accounts and times come from the trade site; rates from the price file)

| # | Where | Finding | Verdict |
| --- | --- | --- | --- |
| E1 | `sp.ts:56-58` | `inDivines` checks `amount <= 0` but not the product: a finite amount times a huge or NaN rate gives `Infinity`/`NaN`. | change: return `Some` only when the product is finite and > 0. |
| E2 | `sp.ts:74` | `price <= 0` is false for `NaN`, so a NaN value enters the map; `other.price <= NaN` is false and `sort((a, b) => a.price - b.price)` with NaN has no defined order. | change: E1 makes NaN impossible; sort with `f64::total_cmp`. |
| E3 | `api.rs:347` | Already in Rust: listing prices that are not finite or ≤ 0 become `price: None`. | carry (no extra check needed for the amount). |
| E4 | `sp.ts:87-90` | Low outliers: a non-instant listing below 40 % of the (upper) median is dropped as price fixing; instant buyouts are kept (they can really be bought). | carry. |
| E5 | `sp.ts:93-97` | High outliers (troll asks) need no rule: the price is a weighted 25 % point and the range ends at 50 %. | carry. |
| E6 | `sp.ts:95` | A single absurdly cheap instant listing cannot set the price: `max(priceAt(0.25), kept[1].price)`. | carry. |
| E7 | `sp.ts:80` | Unreadable or future `listedAt` → age 0 (`max(0, NaN) \|\| 0`). Clock skew between the site and the PC also lands here. | carry: age 0 for an unparsable or future time. |
| E8 | `sp.ts:71-83` | Account names are only map keys; one seller counts once at their cheapest ask, so one seller with many listings cannot move the price. | carry. |
| E9 | `api.rs:314` | `indexed` is an RFC 3339 string in Rust; nothing parses it yet. | change: parse strictly (see QE3); never panic. |

### Efficiency

| # | Where | Finding | Verdict |
| --- | --- | --- | --- |
| E10 | `sp.ts:71-128` | At most 100 listings (`check.rs:13`): a map, two sorts and one pass. Called once per finished search. | carry. |
| E11 | `sp.ts:123-127` | `priceAt` re-sums weights per share (3 calls). | change: one cumulative pass for the three shares, same comparisons (`sum >= total * share`) for parity. |

### Design

| # | Where | Finding | Verdict |
| --- | --- | --- | --- |
| E12 | `sp.ts:69` | `now = Date.now()` default: hidden clock read. | change: the caller passes ages (or `now`); the estimator is pure. |
| E13 | `sp.ts:68` | `matched = listings.length` default; every real caller passes the search total. | change: required `matched: u32` (`SearchOutcome.total`). |
| E14 | `sp.ts:3-7` | The module imports `usePoeninja` (Vue store) for the text part only. | change: `og-core::estimate` takes rates as a lookup; no store. Text stays out (M4). |
| E15 | `SuggestedPrice.vue:72`, `TradeListing.vue:189` | Panel feeds grouped rows; stash feeds raw listings (`price-item.ts:150`). With the price-ascending sort both give the same result: a row's first listing is its seller's cheapest, ties keep the first. | change: feed `SearchOutcome.listings` (raw); no dependency on `group`. |
| E16 | `TradeListing.vue:19` | No estimate for items with a stack size (a stack's price is not a unit price). | carry: the app skips the estimate when the item has a stack size. |
| E17 | `SuggestedPrice.vue:2` | No estimate without price-file rates: divine-only listings would bias cheap items, which are listed in exalted. | carry: `estimate` is `null` when no rates are loaded. |
| E18 | `sp.ts:9-16`, `30-40` | `PricedListing`/`SuggestedPrice` are plain data; `SuggestedPrice` returns `null` for too few sellers. | change: `Option<Estimate>`, no error type. |

### Simplicity

| # | Where | Finding | Verdict |
| --- | --- | --- | --- |
| E19 | `sp.ts:12`, `pathofexile-trade.ts:1207` | `isMine` needs an account-name config key; owner answer 8 fixed the config keys. | drop (QE2). |
| E20 | `sp.ts:120-127` | When every kept age is 0 (all times unreadable or in the future) every weight is 0, `total` is 0 and every share returns the cheapest: price = `kept[1]`, low = `kept[0]`, high = `kept[1]`. | change: equal weights when the total weight is 0 (QE4). |
| E21 | `sp.ts:86` | `sellers.at(floor(n/2))?.price ?? 0`: the `?? 0` only covers n = 0, which step 6 rejects anyway. | change: return `None` before the median when fewer than 3 sellers. |

### Scope

| # | Where | Finding | Verdict |
| --- | --- | --- | --- |
| E22 | `sp.ts:130-169`, `20-28` | `suggestedPriceText`, `ONE_CHAOS`, `RELIABILITY_TEXT`: text and colours. | defer (M4, port-scope "Estimate text"). |
| E23 | `price-item.ts:120-170` | Stash pricing (`searchPrice`, high-roll fallback to the file price). | drop (not in port-scope). |
| E24 | — | Exchange offers (`ExchangeResult`) get no estimate upstream. | drop (QE1). |

## 3. Algorithm to keep

Input: asks `(divines, account, instant_buyout, age)`, `matched`. Constants (`sp.ts:43-49`, `177-178`):
`PRICE_FIXING_SHARE = 0.4`, `MIN_SELLERS = 3`, `BROAD_SEARCH = 1000`, `HOUR = 3600 s`,
shares `LOW = 0.1`, `PRICE = 0.25`, `HIGH = 0.5`; half-weight age clamped to `[15 min, 12 h]`.

1. Skip a listing without a value in divines (no price, unknown currency, product not finite or ≤ 0).
2. Per account keep the cheapest ask; on a tie keep the first seen (`sp.ts:76`, `other.price <= price`).
   Age = `max(0, now − listed_at)`, 0 when unreadable.
3. Sort sellers by price ascending (stable).
4. `median` = price at index `floor(n / 2)` (upper median for even n).
5. Keep a seller if instant buyout or `price >= median * 0.4`. `left_out = n − kept`.
6. Fewer than 3 kept → no estimate.
7. `typical_age` = kept ages sorted, index `floor(k / 2)`. `half = clamp(typical_age, 15 min, 12 h)`.
8. Weight of each kept seller (price order) = `age / (age + half)`: 0 for new, ½ at `half`, → 1 when old.
   `total` = sequential sum.
9. `price_at(share)` = price of the first seller where the running sum `>= total * share`; index 0 if none.
10. `price = max(price_at(0.25), kept[1].price)`; `low = min(price_at(0.1), price)`;
    `high = max(price_at(0.5), price)`.
11. `spread = high / low`. Reliability: **high** if `k >= 15 && spread <= 1.25 && matched <= 1000`; else
    **medium** if `k >= 8 && spread <= 3`; else **low**.
12. No rounding: values are exact listing prices in divines. Rounding is in the text (M4).

Worked examples (from the tests, recomputed by hand):

- 20 sellers at 1…20 div, all 24 h old (`sp.test.ts:90`): half = 12 h, equal weights; 10 % → 2, 25 % → 5,
  50 % → 10. Price 5, range 2–10, spread 5 → **low** despite 20 sellers.
- `AMULET`, 18 sellers (`sp.test.ts:69-88,103`): typical age 5 h → half 5 h; price 35, range 30–45, spread 1.5,
  18 sellers → **medium** (high needs spread ≤ 1.25). Adding three sellers at 10–12 div listed 0.5–2 h ago (half now 4 h):
  their weights are 0.11–0.33, the price stays 35.
- Same plus three at 10–12 div listed 72 h ago (`:118`): weights ≈ 0.92 each, the price drops to 12.
- `[1 div, 90 h], [10, 1 h], [12, 1 h]` (`:138`): half 1 h; the old 1-div ask carries ~50 % of the weight, so
  `price_at(0.25)` = 1, raised to `kept[1]` = 10; low 1.
- Reliability edges (`:209`): 15 sellers, 7 at 10 and 8 at 12.5 → 10 / 10 / 12.5, spread 1.25 → **high**; 12.6 →
  **medium**. 8 sellers, 3 at 10 and 5 at 30 → spread 3 → **medium**; 30.1 → **low**.

Parity note: the shares compare `running_sum >= total * share` with the same f64 operations in the same order, so
equal-weight cases (`:90`, `:209`) hit the same boundaries as in JS.

## 4. Upstream tests (`sp.test.ts`, 16 cases)

| Test | Line | What | Verdict |
| --- | --- | --- | --- |
| inDivines: multiplies the amount by the rate | 34 | 4 × 0.25 = 1 | port |
| inDivines: takes a Divine Orb price as it is | 40 | `divine` needs no rate | port |
| inDivines: undefined without a rate, price or positive amount | 44 | three `None` cases | port; add NaN/∞ rate and overflow (E1) |
| takes the 25% point … from 10% to 50% | 90 | 1…20 → 5, 2–10, low | port |
| gives a new listing little weight | 103 | `AMULET` 35, 30–45, medium; desperate sellers keep 35 | port |
| lowers the price for cheap listings that no one bought | 118 | 72 h-old cheap asks → < 25 | port |
| compares the ages with those of the same item | 126 | fast-selling item → 10 | port |
| counts an age from days on much like one of 12 hours | 132 | clamp at 12 h → 11 | port |
| never takes the cheapest seller alone | 138 | price 10, low 1 | port |
| counts a listing with an unreadable time as new | 144 | age 0 → 10, low 10, 4 sellers | port (input: an unparsable `indexed`) |
| counts each seller once, at the seller's cheapest | 154 | 4, 2–4, 3 sellers | port |
| leaves out own listings and listings without a value | 171 | own, unknown currency, 0 | port without the `isMine` part (E19) |
| leaves out a cheap non-instant listing, keeps a cheap instant one | 182 | 3.9 dropped, 4 kept, instant 3.9 kept | port |
| returns null for fewer than three sellers | 201 | four `None` cases | port |
| rates the reliability from sellers and range | 209 | the edges in §3 | port |
| at most medium when the search matched more than 1000 | 231 | 1000 high, 1001 medium; 3 sellers → low | port |

Added: all ages 0 (E20, per QE4); a NaN rate never reaches the sort (E2); one case on recorded listings from
`tests/fixtures/trade/recorded/` (the M3 exit criterion "matches Kalandra's on the same recorded listings"), with the
expected value computed once by running Kalandra's function on the same input.

## 5. Proposed Rust shape

`og-core::estimate` (`crates/core/src/estimate.rs`), header
`// Ported from Kalandra renderer/src/web/price-check/trade/suggested-price.ts @ 32381f7 (AGPL-3.0).`

```rust
/// One listing as the estimator sees it.
pub struct Ask<'a> {
    pub divines: f64,          // finite, > 0
    pub account: &'a str,
    pub instant_buyout: bool,
    pub age: Duration,         // ZERO when unreadable or in the future
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reliability { High, Medium, Low }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Estimate {
    pub price: f64, pub low: f64, pub high: f64,   // divines
    pub reliability: Reliability,
    pub sellers: u32, pub left_out: u32,
}

/// Value of a listing price in divines; `rate` = divines per unit of a currency trade tag.
pub fn in_divines(price: &Price, rate: impl Fn(&str) -> Option<f64>) -> Option<f64>;

/// Asks from fetched listings: unpriced ones skipped, ages from `indexed` and `now`.
pub fn asks<'a>(listings: &'a [Listing], rate: impl Fn(&str) -> Option<f64>, now: SystemTime) -> Vec<Ask<'a>>;

/// `None` for fewer than three sellers after the cleaning.
pub fn estimate(asks: &[Ask], matched: u32) -> Option<Estimate>;
```

- No error type: bad input is skipped, too few sellers is `None`.
- `rate` is a closure so `og-core::estimate` does not depend on the price client's types; the app passes
  `|tag| prices.divines_per(tag)` (name per the price-client design). `divine` is 1 without the lookup.
- `estimate` is what the tests drive (ages given directly, like `hoursAgo`); `asks` is tested for parsing and skips.
- App (`crates/app/src/check.rs:119-131`): after `search`, when rates are loaded and the item has no stack size,
  add `"estimate": Estimate | null` to the search `outcome`. Exchange output unchanged (QE1).
- Differences to list in architecture "Provenance": E1/E2 finite guard, E12/E13 no defaults, E15 raw listings,
  E19 no own-listing filter, E20 if adopted, E22 text deferred.

## 6. Open questions

- **QE1. Estimate for exchange offers?** (a) none, as Kalandra; the reference price from the price file covers
  currency; (b) run `estimate` on offers (`pays / items` in divines, `indexed` ages). Recommend (a).
- **QE2. Leave out the user's own listings?** (a) drop `isMine` (no account-name key, owner answer 8); (b) add an
  `account` config key. Recommend (a); revisit if own listings skew a check.
- **QE3. Parsing `indexed` (RFC 3339).** (a) a strict hand-written parser for the site's `YYYY-MM-DDTHH:MM:SSZ`, ~20
  lines, tested; (b) the `jiff` or `time` crate. Recommend (a): one fixed format, no new dependency; unparsable →
  age 0 (E7).
- **QE4. All ages 0 (E20).** (a) keep Kalandra's result (price = second cheapest); (b) equal weights when the total
  weight is 0. Recommend (b): one-line difference, recorded in Provenance; no real search hits it unless every time
  is unreadable.
- **QE5. Partial searches** (`SearchOutcome.partial`, rate-limited). (a) estimate from what was fetched, as
  Kalandra; (b) cap reliability at medium. Recommend (a); `partial` is already in the output.
