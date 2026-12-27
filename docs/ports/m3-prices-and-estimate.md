# M3 port: prices and estimate

Review before and design ([porting process](../plan.md#porting-process), steps 2–4) for M3. No Rust code yet.

## 1. Header

- Unit: M3: the price service (`og-prices`), the price file client and reference prices (`og-core::prices`), the
  estimator (`og-core::estimate`), and their output in `check --json`.
- Upstream: Kalandra `32381f70` (AGPL-3.0): `priceService/price_service/*.py` and tests, `namespaceMap.json`,
  `renderer/src/web/background/Prices.ts` and tests, `renderer/src/web/price-check/trade/suggested-price.ts` and
  test. Exiled Exchange 2 `a025aebe` (MIT): `price-check/trends/getDetailsId.ts` lines 1–158.
- Scope: [port-scope](../port-scope.md), the "Reference prices (EE2)" and "Kalandra" tables, owner answers 9, 10,
  15; decisions 5, 6, 14.
- Date: 2026-12-27.
- Full findings, with `file:line` and verdicts, are in three appendices; this document summarises them and decides
  the design:
  - [review-price-service](m3/review-price-service.md): poe.ninja client, transform, cycle, files, entry (IDs `S…`,
    questions `QS…`).
  - [review-price-client](m3/review-price-client.md): `Prices.ts`, `getDetailsId.ts` (IDs `C…`, `L…`, questions
    `QC…`).
  - [review-estimator](m3/review-estimator.md): `suggested-price.ts` (IDs `E…`, questions `QE…`).

Upstream read: about 1,000 lines of Python and 1,300 of tests and fixtures; about 900 lines of TypeScript and 700 of
tests.

## 2. Review before: summary

### Security

- poe.ninja responses are read with no size limit, and redirects are followed, even to `http://` (S1, S2). Verdict:
  reuse `og-core`'s `HttpTransport`, which already caps the body, follows no redirect and times out.
- Values from poe.ninja are copied into the price file unchecked; NaN and infinity would become `null` in Rust
  (S5, S8). Verdict: typed lines, non-finite numbers fail the league.
- The client reads the price file by substring search (`indexOf`, partial `JSON.parse`), throws inside a lookup on
  odd names, and never checks that prices are in divines (C1–C5). Verdict: parse once with serde into an index,
  validate, and reject a bad file as a whole while keeping the last good one.
- League names become file names on both sides (S4). Verdict: one `league_file_name` in `og-core`, tested with
  Kalandra's cases (`../../etc/passwd` → `etcpasswd.json`).
- Listing prices are untrusted: a bad rate gives NaN, which passes `price <= 0` and breaks the sort (E1, E2).
  Verdict: keep a price only if it is finite and above 0; sort with `total_cmp`.

### Efficiency

- The client searches the file text on every lookup (C6). Verdict: a `HashMap` built once per download.
- The service is sequential by design (one request a second), which is right for poe.ninja; no change.

### Design and separation of concerns

- Kalandra's client mixes the price file with display (core currency choice, `autoCurrency`, add/compare, icons)
  (C10–C16). Verdict: `og-core::prices` parses and looks up; display conversion is M4's.
- `og-core` stays headless: no disk and no timers. The app owns the cache and the refresh, as it already does for
  the trade lists.
- The estimator defaults `now` and the matched count (E12, E13). Verdict: a pure function; callers pass both.
- The category table is needed by both the service (what to fetch) and the client (type to namespace). Verdict: it
  lives in `og-core::prices`, and `og-prices` depends on `og-core` (changes owner answer 10, question 1).

### Simplicity

- Under run-once (decision 14) the service's ETag cache and last-good-copy fallback never hit (S10). Verdict: drop.
- The price file's key order and the self-checks for Kalandra's text search (S6) matter only to Kalandra's client.
  Verdict: keep the format (field names, shapes, units) so the fixtures stay shared, but no byte-for-byte or
  key-order contract; our client parses JSON.
- EE2's lookup has branches that can never match the file: waystones, non-unique bases, Filled Coffin, unique flask
  and relic variants (L3–L6). Verdict: drop; uniques take their base as the variant (question 9).
- The estimator does not need the grouping of rows: each seller counts once at their cheapest ask, so raw listings
  give the same result (E15).

### Scope

- Dropped as agreed: the league list (one league, answer 14), the schedule loop, Docker files, history (deferred),
  poeprices, EE2's price file client, the unique variant table, the estimate text (M4).
- New, not in Kalandra: a disk cache of the price file in the app (question 5).

## 3. Price service (`og-prices`)

Behaviour kept from Kalandra (details in [review-price-service §3](m3/review-price-service.md#3-behaviour-to-keep)):

- **One league**, named by `--league` (answer 14); poe.ninja's league list is not fetched. Per category in table
  order, the exchange overview (`exchange/current/overview?league=…&type=…`) or the stash overview
  (`stash/current/item/overview?…`). One request at a time, 1 s pause after each, 30 s timeout.
- Any failed request (a 429 included) fails the run, and last hour's file stays. With one league and no retry,
  Kalandra's count of three 5xx in a row is not needed (review after).
  A league whose file name is empty or `index` is refused before any request.
- Transform: each response's `core` gives its divine factor; prices become divines; the `Currency` response gives the
  file's `core.rates` (units per divine). Lines missing a name or a number are skipped.
- Output: `<league_file_name>.json` and `index.json` last (`generatedAt`, `leagues` with the one entry, `failed`),
  each written atomically (temp file, fsync, rename, fsync dir).

Shape:

| Module | Holds |
| --- | --- |
| `main.rs` | clap `Args { league, output }`, `tracing-subscriber`, exit code |
| `ninja.rs` | `NinjaClient<T: Transport>`: `overview(league, category)`, pause, 5xx count, `Retry-After` |
| `transform.rs` | pure: divine factor, `Core`, typed exchange and stash lines, `PriceFile` (serde types) |
| `cycle.rs` | `run(client, output, now) -> Result<Index, StopError>`, per-league build |
| `files.rs` | `write_atomic(dir, name, bytes)` |

- Async on a current-thread tokio runtime, through `og-core`'s `Transport` (no `reqwest::blocking`, no second HTTP
  setup). `HttpTransport` gets a constructor taking the User-Agent and timeout.
- Errors (`thiserror`): `FetchError`, `StopError { RateLimited, ServerErrors, League, Write }`, `LeagueError`.
- Price file types live in `og-core::prices` (serde, both directions), so the writer and the reader share them.
- New dependencies: `percent-encoding` (query values), `humantime` (`generatedAt`); `tempfile` for tests. No
  `httpdate`: `Retry-After` is only logged (answer 2).
- Tests: Kalandra's 40-odd cases over a fake `Transport` replaying the recorded fixtures
  (`tests/fixtures/ninja/*`, `price_file.json`), as the trade tests do; the pause recorded, not slept. Cases that
  test the dropped ETag cache, fallback, schedule loop and history are not ported (list in the appendix §4).
- Deployment: flake package and NixOS module (timer hourly, a system user, the output folder made by tmpfiles and
  served by the ingress)
  are plan items of their own.

## 4. Price file client and reference prices (`og-core::prices`)

```rust
pub struct PriceFile { rates: HashMap<String, f64>, entries: HashMap<PriceKey, Entry> }
pub struct Entry { pub divines: f64, pub details_id: Option<String>, pub category: &'static Category }
pub struct PriceKey { pub namespace: Namespace, pub name: String, pub variant: Option<String> }
pub struct Category { pub kind: &'static str, pub namespace: Namespace, pub exchange: bool, pub ninja_path: &'static str }
pub const CATEGORIES: &[Category];                  // namespaceMap.json, 23 rows

impl PriceFile {
    pub fn parse(body: &[u8]) -> Result<Self, PriceFileError>;  // validates: primary is divine, values finite > 0
    pub fn get(&self, key: &PriceKey) -> Option<&Entry>;
    pub fn rate(&self, currency: &str) -> Option<f64>;           // units per divine, for M4
}
pub fn price_key(item: &Item) -> Option<PriceKey>;               // EE2 getDetailsId, trimmed
pub fn divines_per(prices: &PriceFile, data: &GameData, trade_tag: &str) -> Option<f64>;
pub fn league_file_name(league: &str) -> Result<String, PriceFileError>;
pub async fn download<T: Transport>(t: &T, base: &Url, league: &str) -> Result<Vec<u8>, PriceFileError>;
```

- Item to key: gems by name (EE2 ignores level and quality); uniques by name with their base as the variant; tablets
  by name and rarity; everything else in its data namespace by name (uncut gems carry their level in the name).
  Weapons, armour, accessories and waystones that are not unique have no reference price.
- Converting a listing price needs the currency's line by trade tag: `GameData` gets a trade-tag index.
- The app (`oriath-gold`) owns the cache and the refresh: `cache_dir()/prices/<file>`, downloaded when 31 min old or
  older, written atomically only after `PriceFile::parse` succeeds; a failed download keeps the cached copy (any
  age, with its time in the output). Refresh on a check, as Kalandra (no timer while idle).
- `check --json` gains `"prices": { "age_seconds" }` and `"reference": { "divines", "key", "category", "details_id" }`,
  each `null` without a price file or entry.
- Tests: Kalandra's client cases on the shared `price_file.json` (one copy, under `crates/prices/tests/fixtures/`);
  `download` over a fake `Transport`; keys from the parser fixtures; the app cache against a temp dir.

## 5. Estimator (`og-core::estimate`)

Kalandra's algorithm, constants unchanged (details in [review-estimator §3](m3/review-estimator.md#3-algorithm-to-keep)):
per seller the cheapest ask; drop asks under 40 % of the median unless instant buyout; at least 3 sellers; weights
by age against the typical age (clamped 15 min–12 h); price at the 25 % weight share, raised to the second-cheapest;
range at 10 % and 50 %; reliability from seller count, spread and match count.

```rust
pub struct Ask<'a> { pub divines: f64, pub account: &'a str, pub instant_buyout: bool, pub age: Duration }
pub enum Reliability { High, Medium, Low }
pub struct Estimate { pub price: f64, pub low: f64, pub high: f64, pub reliability: Reliability,
                      pub sellers: u32, pub left_out: u32 }

pub fn asks<'a>(listings: &'a [Listing], rate: impl Fn(&str) -> Option<f64>, now: SystemTime) -> Vec<Ask<'a>>;
pub fn estimate(asks: &[Ask], matched: u32) -> Option<Estimate>;
```

- No error type: unpriced asks are skipped; too few sellers is `None`.
- `check --json` adds `"estimate"` to a search outcome (not for stackables, as Kalandra).
- Tests: Kalandra's 16 cases, recomputed by the reviewer with matching results.

## 6. Differences from upstream to record

- The body cap, no redirects, typed and finite values (S1, S2, S5, S8); no ETag cache or fallback (S10); the
  `Retry-After` state file; a non-zero exit when a run stops or a write fails (QS5).
- The client parses JSON once; no text-search contract; a bad file is rejected whole (C1–C5).
- Uniques use their base as the variant (L5); the dead lookup branches are dropped (L3–L6).
- The estimator's finite guard, no hidden defaults, raw listings, no own-listing filter (E1, E2, E12, E13, E15,
  E19); equal weights when every age is 0 if question 13 agrees (E20).
- A disk cache in the app (Kalandra keeps the file in memory).

## 7. Questions for the owner

Each has a recommendation; the appendices give the details.

| # | Question | Recommendation |
| --- | --- | --- |
| 1 | Where the category table and `league_file_name` live (QS1, QC4) | `og-core::prices`; `og-prices` depends on `og-core` (changes answer 10) |
| 2 | `Retry-After` across runs (QS2) | A `not_before` state file; a run before it logs and exits 0 with no request |
| 3 | ETag cache and fallback (QS3) | Drop: dead under run-once |
| 4 | A 404 on one category (QS4) | Fails the league, as Kalandra |
| 5 | Disk cache of the price file in the app (QC1, QC2) | Yes, fresh for 31 min; any age when offline, its time shown |
| 6 | Price service URL (QC3) | Config key `price_service`, https only; no reference prices without it |
| 7 | Exit status (QS5); `index.json` (QS6); fixed values as constants (QS7); typed lines (QS8) | Non-zero on a stopped run; keep `index.json`; constants; typed |
| 8 | Refresh trigger (QC8) | On a check when 31 min old, as Kalandra |
| 9 | Unique variant (QC5) | The base for every unique |
| 10 | Keep `details_id` and the poe.ninja path for an M4 link (QC6) | Yes |
| 11 | Display conversion (`autoCurrency`, the "1 div" rule) (QC9) | Defer to M4 |
| 12 | Private leagues (QC10) | No reference prices |
| 13 | Estimator: exchange offers (QE1); own listings (QE2); `indexed` parsing (QE3); all ages 0 (QE4); partial searches (QE5) | None; no filter; a small strict parser; equal weights; estimate anyway |

## 8. Owner answers (2026-12-27)

Design approved with these answers.

| # | Answer |
| --- | --- |
| 1 | The category table and `league_file_name` live in `og-core::prices`; `og-prices` depends on `og-core` (replaces answer 10) |
| 2 | **No state file**: a 429 stops the run, and the hourly timer is the wait. A `Retry-After` longer than an hour is not honoured across runs; recorded as a difference |
| 5, 6 | Disk cache in the app, fresh for 31 min, stale copy offline with its age; config key `price_service`, https only |
| 3, 4, 7–13 | As recommended in §7 |
| 14 | **One league only**: the current softcore trade league, set by `--league` in the NixOS module and changed by the owner each league. Kalandra's league list, its 12-league cap and the file-name clash rule are dropped, with their tests |

## 9. Order of work

1. `og-core::prices`: categories, `league_file_name`, price file types and `parse`, `price_key`, trade-tag index,
   `divines_per`, `download`; tests on the shared fixture.
2. `og-prices`: ninja client, transform, cycle, files, main; Kalandra's service tests.
3. `og-core::estimate` and its 16 cases.
4. The app: config key, cache and refresh, `reference` and `estimate` in `check --json`.
5. Flake package and NixOS module; deploy on the homelab (owner's host); one live run by hand.
6. Review after.
