# M3 review before: price file client and price lookup id

Review before ([porting process](../../plan.md#porting-process), step 2) for the M3 units "Price file client" and
"Price lookup id". Input for the design (step 4). No Rust code.

- Upstream: Kalandra `32381f70` (AGPL) for `Prices.ts`; EE2 `a025aebe` (MIT) for `getDetailsId.ts` 1–158.
- Scope: [port-scope](../../port-scope.md) rows "Price file client", "Price lookup id", "Unique variants" (drop),
  "EE2 price file client" (drop); owner answers 9 and 15; decisions 6, 14, 26.
- Paths: `K/` = Kalandra `renderer/src/web/`, `E/` = EE2 `renderer/src/web/`, `KS/` = Kalandra `renderer/specs/web/`,
  `PS/` = Kalandra `priceService/`. Date: 2026-12-26.

## 1. Files read

| File | Lines | Read |
| --- | --- | --- |
| `K/background/Prices.ts` | 565 | all |
| `K/background/price-source.ts` | 11 | all (league file name, URL) |
| `KS/prices.test.ts` | 162 | all |
| `KS/prices-league.test.ts` | 51 | all |
| `KS/prices-load.test.ts` | 56 | all |
| `KS/prices-selection.test.ts` | 206 | all |
| `E/price-check/trends/getDetailsId.ts` | 347 | 1–158 (159–347 is the dropped variant table) |
| `K/price-check/trends/getDetailsId.ts` | 87 | all, diffed against EE2 |
| `renderer/public/data/namespaceMap.json` (Kalandra) | 125 | all (23 categories) |
| `PS/price_service/transform.py`, `service.py` | 194 + 127 | all (what writes the file; the service is another review) |
| `PS/tests/fixtures/price_file.json`, `league_files.json`, `ninja/*.json` | 1 + 7 + 5 files | all |
| `K/price-check/trade/pathofexile-trade.ts` | — | 1128–1210 (listing price in divines) |
| `K/price-check/trade/suggested-price.ts` | — | 52–59 (`inDivines`) |
| `K/price-check/PriceCheckWindow.vue` | — | 280–293 (when a load is asked for) |
| Callers of `usePoeninja` (grep) | — | `StackValue`, `PriceTrend`, `RelatedItems`, `ExtractionValue`, `ItemSumPrice`, stash and expedition pricers |

Also: `crates/core/src/prices.rs` (stub), `item.rs`, `data.rs`, `data/items.rs`, `trade/transport.rs`,
`crates/app/src/check.rs`, `config.rs`, workspace `Cargo.toml`.

## 2. Review before

Verdicts: **carry**, **drop**, **change** (carry the behaviour, change the shape). C = client (`Prices.ts`),
L = lookup id (`getDetailsId.ts`).

### Security (the downloaded file is untrusted)

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| C1 | The file is never parsed as JSON. `findInDatabase` finds `{"name":"X","variant":"Y","primaryValue":` by `indexOf`, then `JSON.parse`s up to the next `}}`. A name holding `}}`, a line without `sparkline`, or reordered keys yields a wrong slice; `JSON.parse` then throws inside a lookup, which nothing catches (`findPriceByQuery` is called from views). | `Prices.ts:438-460` | change: parse once with serde into typed structs; a file that does not parse is rejected as a whole and the previous one kept. |
| C2 | `parseXchg` slices from `{"rates":` to the first `"}`; a missing key throws `SyntaxError` (caught only because `load` catches everything). | `462-468` | change: `core.rates` is a typed field; missing = `PriceFileError::NoRates`. |
| C3 | No check that the file is in divines. The service guarantees `core.primary == "divine"` (`transform.py:132-139`), the client never looks. | `199-214` | change: reject a file whose `primary` is not `divine`. |
| C4 | Values are not validated: `primaryValue` may be 0, negative or huge; rates only pass a loose "some rate ≥ 10" test, and `xchgRate || 9999` hides a missing one. | `206-214`, `271`, `289`, `312` | change: skip a line whose value is not finite and > 0 (logged at debug, counted); rates must be finite and > 0. No 9999 fallback. |
| C5 | No size limit: `response.text()` reads whatever comes. | `197` | change: `Transport::send(.., body_limit)` with a cap (proposal 16 MiB; today's files are far below, to measure on the homelab). |
| C6 | League file name: lowercase, `[^a-z0-9]` removed, `.json` (`../../etc/passwd` → `etcpasswd.json`). Safe for a URL and a cache path. The service also refuses an empty slug and `index.json` (`transform.py:63-73`); the client does not. | `price-source.ts:5-7` | carry, plus the two refusals (`PriceFileError::BadLeague`). The cache path is built only from this name, never from the raw league. |
| C7 | URL: `kalandra.ashoal.com/prices/<file>` without a scheme; Electron's proxy prefixes `https://` (`main/src/proxy.ts:68`). Host hard-coded. | `price-source.ts:2,9-11` | change: base URL from the config (QC3), `https` only, file name appended with `Url::join`; no query string, no secrets. |
| C8 | poe.ninja link built from the untrusted `detailsId` and section `url` (`.../poe2/economy/<league>/<url>/<detailsId>`). | `234-258` | defer with the link (QC6); when built, the id is percent-encoded as one path segment. |

### Efficiency

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| C9 | Each lookup is a linear `indexOf` over the section text (whole file kept as strings) plus a `JSON.parse`. | `438-460` | change: one `HashMap<PriceKey, Entry>` built at load; lookups are O(1) and need no parse. |
| C10 | `priceCache` memoises `primaryValue × count` per `ns:name:variant:count`, reset on each load: a cache for one multiplication. | `155`, `315-328` | drop. |
| C11 | `namespaceMap.json` is fetched again on every load. | `186-190` | change: a compiled-in table (QC4). |
| C12 | Downloads run on the renderer's event loop; lookups are synchronous on memory. Good shape. | `157-227` | carry: download and parse on the worker thread; the UI and the estimator read an `Arc<PriceFile>` swapped in whole. Nothing per check waits on the network. |

### Design and separation of concerns

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| C13 | Global Vue state (`createGlobalState`, `shallowRef`, `watch`, `computed`, `readonly`), a `setInterval`, and watchers on the league and the core currency. | `116-153`, `402-418` | drop: `og-core` gets pure functions and an async fetch over `Transport`; the app owns scheduling and state. |
| C14 | Electron plumbing: `Host.proxy`, `logToMain`, `AbortController`. | `191`, `166-168`, `219-226` | drop; errors are a typed enum, logged with `tracing` by the app. One refresh at a time replaces the abort. |
| C15 | Core-currency choice (exalted or chaos, from the widget config, falls back to exalted below 5 chaos/div) and the currency list with icons and translated names. | `82-147`, `173-184`, `203-214` | drop the choice: answer 8 fixes config keys to upstream defaults, and the default is `exalted` (`K/Config.ts:644`), so the chaos branch never runs. Icons and names are UI. |
| C16 | `autoCurrency` (divines → core currency, shown in divines above 94 % of a divine, "1 div" within ±6 %) and `displayRounding`. | `265-313`, `515-558` | defer to M4 with "Estimate text" (port-scope row deferred); M3 outputs divines only (QC9). |
| C17 | `addPrice`, `subtractPrice`, `comparePrice`, `toDivine` (throws on a currency mismatch). Used only by `ExtractionValue`, `ItemSumPrice`, `QualityEditor`, anointment costs. | `330-400` | drop: no caller in scope. |
| C18 | `ITEM_DROP` (bundled drop table for "related items"). | `119`, `171`, `430` | drop: not in scope. |
| C19 | `findPriceByQuery` returns nothing without a selected league; the league only feeds the link. | `249-258` | drop: the league is a config key, always set; a `PriceFile` is already one league's. |
| C20 | Load gate: only listed, non-private leagues on realm `pc-ggg` (`Leagues.ts:34`). | `158-159` | carry: no price file for a private league (QC10); the realm is always `pc-ggg`. |
| L1 | `getCurrencyDetailsId(tradeTag)`: trade tag → item ref via `TRADE_TAG_TO_REF`, ns `ITEM`; unknown tag returns the fake `{ns:"nan ns"}` so the lookup misses. Used for every listing's price in divines (`pathofexile-trade.ts:1164-1205`, `suggested-price.ts:52-59`). | `getDetailsId.ts:6-17` | change: `Option<PriceKey>`, `None` for an unknown tag. Needs a trade-tag index in `GameData` (none today; built once at load). `divine` is 1 without a lookup (`inDivines`); the file has no Divine Orb line. |

### Simplicity (dead paths, PoE 1 leftovers)

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| C21 | `NinjaSchema` with `schemaVersion` and a warning for other versions; the map is ours. | `14-23`, `470-482` | drop with the compiled table. |
| C22 | Unused fields: `cx` (only for the link), `id`, `volumePrimaryValue`, `maxVolume*`, `sparkline` (trend view). | `25-49` | change: read `name`, `variant`, `primaryValue`, `detailsId`; ignore the rest (serde skips unknown keys). Trend and volume are not in scope. |
| C23 | Timers: 4 min retry tick, 31 min update interval, 20 min interest span. | `66-68`, `157-165`, `229-232`, `402-404` | change: keep 31 min and the interest rule; the 4 min tick becomes "at most one attempt per 4 min after a failure", checked when a check asks (QC8). |
| L2 | `forSkillGem` keeps 20 lines of commented-out PoE 1 level/quality/corruption rules; the result is name only. | `87-119` | change: name only, no dead code. |
| L3 | `isValuableBasetype` / `forBasetype`: normal–rare equipment priced by base and influence (PoE 1). The price file has no base category, so the lookup always misses. Kalandra returns nothing for equipment. | `19-36`, `64-66`, `121-132` | drop: non-unique equipment gets no key. |
| L4 | Filled Coffin branch (PoE 1 necropolis, with a `console.log`). | `67-79` | drop. |
| L5 | Map branch: `mapBlighted` prefix (PoE 1) and variant `T<tier>, Gen-18` (PoE 1 map series). No price-file category holds waystones. | `42-53` | drop: waystones get no key (listings only). |
| L6 | Unique variant: none for flasks, `"Relic"` for relics, else the unique's base. The service writes `variant = line.variant or line.baseType` (`transform.py:178`), so flasks and relics would never match. Kalandra uses the base for every unique. | `134-150` | change: the base for every unique (QC5). |
| L7 | `getUniqueVariant` and its call (commented out). | `141`, `158-347` | drop (answer 15). |

### Scope

| # | Finding | Verdict |
| --- | --- | --- |
| S1 | Disk cache: `Prices.ts` keeps the file in memory only. The plan's "download and cache" and the headless `check --json` (a new process per run) need a disk copy. | change: new behaviour, in the app (QC1, QC2). Record as a difference. |
| S2 | Kalandra's `getDetailsId.ts` is not in port-scope; only EE2's is. Its changes (L3, L6) are reached here from EE2's own default branch and from the service's output, not by porting Kalandra code. | carry from EE2; cite Kalandra only as confirming. |
| S3 | `Prices.ts` callers outside scope (stash pricer, expedition prices, related items, item search, extraction value). | drop with their features. |

## 3. Behaviour to keep

**File format** (`transform.py:188-194`, compact JSON, UTF-8, no NaN):

```json
{"core":{"rates":{"exalted":541.6,"chaos":8.53},"primary":"divine","secondary":"chaos"},
 "itemOverviews":[
  {"type":"Currency","lines":[{"name":"Exalted Orb","primaryValue":0.001846,"detailsId":"exalted-orb","id":"exalted",
     "volumePrimaryValue":84.5,"maxVolumeCurrency":"divine","maxVolumeRate":541.6,"sparkline":{...}}]},
  {"type":"UniqueWeapons","lines":[{"name":"Redbeak","variant":"Shortsword","primaryValue":5863,
     "detailsId":"redbeak-shortsword","sparkline":{...}}]},
  {"type":"PrecursorTablets","lines":[{"name":"Ritual Tablet","variant":"Magic","primaryValue":0.193,...}]}]}
```

- `rates[c]` = units of `c` per divine. `primaryValue` = divines per unit, for exchange and stash lines alike.
- Exchange lines never have `variant`; stash lines have it from poe.ninja's `variant` or `baseType`.
- Key order matters to Kalandra's text search only; serde does not care.
- `type` → (namespace, exchange?, poe.ninja path) by `namespaceMap.json`: 13 exchange types under `ITEM`
  (Currency, Fragments, Abyss, UncutGems, Essences, SoulCores, Idols, Runes, Ritual, Expedition, Delirium, Breach,
  Verisium), `LineageSupportGems` under `GEM`, 8 stash types under `UNIQUE` (weapons, armours, accessories, flasks,
  charms, jewels, tablets, relics), `PrecursorTablets` under `ITEM`. A type not in the table is skipped.
- Note for the service review: the fixture's Redbeak is 5863 divines with factor 1; check the units of stash lines.

**URL and file name:** `<base>/<league_file_name(league)>`; Kalandra's base is `https://kalandra.ashoal.com/prices/`.
`league_file_name`: lowercase, keep `[a-z0-9]`, add `.json`; refuse empty and `index` (`Runes of Aldur` →
`runesofaldur.json`, `HC Runes of Aldur` → `hcrunesofaldur.json`, `../../etc/passwd` → `etcpasswd.json`).

**Refresh** (`Prices.ts:157-165`, `229-232`, `402-404`, `PriceCheckWindow.vue:291-293`):

- A successful price check marks interest. A load runs when interest is under 20 min old and the file is 31 min or
  older (or never loaded). The 4 min tick retries a failed load while interest lasts.
- A failed load keeps the previous data and logs a warning (`No price file for <league> (<status>)`).
- A league change clears the data and loads at once (`406-413`). In our app the league is config; a different
  league is a different cache file, so one league's prices never serve another.
- The service writes hourly (decision 14); 31 min means at most one stale half-hour.

**Offline or bad file:** no prices → listings only, no reference price, the estimator skips listings in currencies
it cannot convert (Kalandra `inDivines` returns `undefined`). A bad download never replaces a good cached file.

**Rate maths:**

- Listing price in divines (`suggested-price.ts:52-59`): amount ≤ 0 → none; `divine` → amount; else
  `amount × primaryValue(ITEM, ref of trade tag)`; unknown tag or missing line → none.
  Example: 120 `exalted` → 120 × 0.001846 = 0.2215 div; 3 `chaos` → 0.3519 div.
- Rates: `rates.exalted` = 541.6 ex/div. Equivalent to `1 / primaryValue(Exalted Orb)` = 541.7; the client uses
  `primaryValue` for listings and `rates` only for display (C16).

**Item → entry** (`PriceKey { namespace, name, variant }`, EE2 order kept):

| Item | Key | Fixture result |
| --- | --- | --- |
| Gem category (active, support, meta) | `(Gem, ref_name, None)`; no level, quality or corruption (L2) | lineage supports hit `LineageSupportGems`; other gems miss |
| Unique (has `base.unique`) | `(Unique, ref_name, Some(unique.base))` | Redbeak → `(Unique, "Redbeak", "Shortsword")` → 5863 |
| Unique without unique data | none | — |
| Tablet, not unique | `(Item, ref_name, Some(rarity.as_str()))` | Magic Ritual Tablet → 0.193 |
| Weapon, armour, accessory, quiver (not unique) | none (L3) | — |
| Waystone | none (L5) | — |
| Anything else (currency, stackables, uncut gems, fragments, runes, omens…) | `(base.namespace, ref_name, None)` | Exalted Orb → 0.001846; `Uncut Skill Gem (Level 19)` carries its level in the ref name |

- A key matches only a line with the same name and the same variant presence: `Exalted Orb` under `Unique` misses.
- Duplicate keys in a file: the first wins (Kalandra returns the first section's first match), logged.

## 4. Upstream tests

| File | Case | Verdict |
| --- | --- | --- |
| `prices.test.ts:35` | parseXchg | port: rates read from a file (inline JSON instead of a text fragment). |
| `:51` | splitJsonBlob | drop: tests text splitting that does not exist; covered by the next case. |
| `:70` | reads the price file the price service writes | port: rates, the three sections, the four lookups (Exalted, Redbeak, Ritual Tablet Magic, Exalted under UNIQUE misses). |
| `:109` | throws on a file without rates | port: `NoRates`. |
| `:117` | no overview with a map of another schema version, warns | drop: the map is compiled in (C21). |
| `:133` | leaves out an overview whose type the map does not list | port. |
| `:154` | names league files the way the price service does | port, from the shared `league_files.json`, plus `index` and empty refused. |
| `prices-league.test.ts:36` | links to poe.ninja in the selected league; none without a league | drop the league half (C19); the link half follows QC6. |
| `prices-load.test.ts:35` | reports the initial load until the load that replaced it ends | drop: Vue loading state and abort (C13, C14). Replaced by an app test: one refresh at a time. |
| `prices-selection.test.ts:81` | drops converted prices while the new league downloads | change: test that a cached file is only read for its own league. |
| `:97` | drops converted prices when the reload after a core currency change fails | drop: no core-currency choice (C15). |
| `:116` | sends the error to main's log | drop: Electron log; a 404 becomes `PriceFileError::Status(404)`, tested on the fetch. |
| `:135` | converts in Exalted Orbs below 5 chaos/div | drop: chaos core never selected (C15). |
| `:151` | converts in Chaos Orbs from 5 chaos/div | drop: same. |
| `:171` | writes less than one chaos in chaos | drop: chaos core. |
| `:181` | writes Exalted Orbs while a chaos is worth less than one | defer to M4 (estimate text). |
| `:192` | currency icons exist | drop: UI assets. |

EE2 `getDetailsId.ts` has no tests. New tests, from parser fixtures: one per row of the item table above, plus
listing conversion (`divine`, `exalted`, unknown tag, amount 0).

New tests for new behaviour: values ≤ 0 or rates missing/≤ 0 rejected or skipped; `primary` not `divine` rejected;
body over the limit refused; cache freshness (fresh, stale, stale + failed download keeps it, bad download does not
overwrite).

## 5. Proposed Rust shape

`og-core::prices` (header: Kalandra `Prices.ts` + `price-source.ts`), `og-core::prices::key` (header: EE2
`getDetailsId.ts`). No new dependency: `serde_json`, `url`, `reqwest` (through `Transport`) and `tracing` are there.

```rust
pub struct PriceFile { rates: HashMap<String, f64>, entries: HashMap<PriceKey, Entry> }
pub struct Entry { pub divines: f64, pub details_id: Option<String>, pub category: &'static Category }
#[derive(Hash, Eq, PartialEq)]
pub struct PriceKey { pub namespace: Namespace, pub name: String, pub variant: Option<String> }
pub struct Category { pub kind: &'static str, pub namespace: Namespace, pub exchange: bool, pub ninja_path: &'static str }
pub const CATEGORIES: &[Category];                     // namespaceMap.json, 23 rows (QC4)

impl PriceFile {
    pub fn parse(body: &[u8]) -> Result<Self, PriceFileError>;     // serde, validate (C1–C4)
    pub fn get(&self, key: &PriceKey) -> Option<&Entry>;
    pub fn rate(&self, currency: &str) -> Option<f64>;              // per divine; for M4's display
}
pub fn price_key(item: &Item) -> Option<PriceKey>;                    // EE2 getDetailsId
pub fn currency_key(data: &GameData, trade_tag: &str) -> Option<PriceKey>;
pub fn in_divines(prices: &PriceFile, data: &GameData, amount: f64, trade_tag: &str) -> Option<f64>;
pub fn league_file_name(league: &str) -> Result<String, PriceFileError>;
pub async fn download<T: Transport>(t: &T, base: &Url, league: &str) -> Result<Vec<u8>, PriceFileError>;

#[derive(Debug, thiserror::Error)]
pub enum PriceFileError {
    BadLeague(String), Status(u16), TooLarge, Transport(#[from] TransportError),
    Json(#[from] serde_json::Error), NoRates, NotInDivines(String),
}
```

- `in_divines` may live with the estimator (it is `suggested-price.ts`'s); either way it takes a `PriceFile`.
- `download` does not go through the trade `Client` or `Limiter` (not the trade site). It reuses `HttpTransport`
  (fixed User-Agent, no redirects, 15 s timeout) and checks the body limit and status. `og-core` stays headless: no
  disk, no timers.
- `oriath-gold` owns I/O and timing, as `check.rs` already does for the trade lists (`check.rs:181-228`):
  `prices::load(config) -> Option<(PriceFile, SystemTime)>` reads `cache_dir()/prices/<file>`, downloads when the
  file is 31 min old or older, writes with `config::write_atomic` only after `PriceFile::parse` succeeds, and falls
  back to the cached copy on failure. The daemon keeps an `RwLock<Arc<PriceFile>>` on the worker and refreshes on a
  check (QC8).
- `check --json` gains `"reference": { "divines", "key", "category", "loaded_at" }` or `null`, and later the estimate.
- Tests: `PriceFile::parse` on the shared `price_file.json` (QC7) via `include_str!`; `download` against a fake
  `Transport` that returns recorded bodies and statuses (as the trade tests do); keys from parser fixtures; cache
  logic in the app against a temp dir and a fake transport. No test reaches the network.

## 6. Open questions

- **QC1 Disk cache.** Kalandra keeps the file in memory only. (a) Cache in `$XDG_CACHE_HOME/oriath-gold/prices/`,
  fresh for 31 min; (b) memory only, so `check --json` downloads every run. **Recommend (a).**
- **QC2 Stale cache offline.** (a) Use any age, with `loaded_at` in the output; (b) refuse after N hours.
  **Recommend (a)**: rates move slowly, and the age is shown.
- **QC3 Price service URL.** Needed in M3 for `check --json` (M4 lists it as a config key). (a) Optional config key
  `price_service = "https://…/prices/"` now, no prices without it; (b) a built-in default URL. https only?
  **Recommend (a), https only.**
- **QC4 Category table.** `og-core` needs `type` → namespace; `og-prices` owns the same table (answer 10) and
  neither may depend on the other. (a) Both hold a copy; a test in `oriath-gold` (dev-dependency on `og-prices`)
  checks they agree; (b) the service writes `ns` into each overview (format no longer Kalandra's); (c) the client
  reads only the type names it needs. **Recommend (a).**
- **QC5 Unique variant.** EE2 gives flasks no variant and relics `"Relic"`; the service writes the base type, so
  those would never match. (a) Base for every unique (EE2's default branch, as Kalandra does); (b) EE2 as is.
  **Recommend (a)**, checked against a recorded flask line once the service runs.
- **QC6 poe.ninja link.** (a) Keep `details_id` and the category path in `Entry` now, build the link in M4;
  (b) drop both. **Recommend (a)**: cheap, and the link is useful in the panel.
- **QC7 Fixture.** `price_file.json` is the service's expected output and the client's input. (a) One copy under
  `crates/prices/tests/fixtures/`, read by `og-core` tests by relative path; (b) a copy in each crate.
  **Recommend (a)**: one contract.
- **QC8 Refresh trigger.** (a) Kalandra's: refresh on a check when 31 min old, at most one try per 4 min after a
  failure, nothing while idle; (b) a timer every 31 min while the daemon runs. **Recommend (a).**
- **QC9 Display conversion.** `autoCurrency`, the ±6 % "1 div" rule, the exalted core currency. (a) Defer to M4
  with the estimate text; (b) port now as pure functions. **Recommend (a)**: M3 outputs divines.
- **QC10 Private leagues.** (a) No reference prices (Kalandra); (b) use the parent league's file.
  **Recommend (a).**

## 7. Review after (2026-12-27)

- Added: first usable line wins (logged at debug), a unique without its record has no key, a cached file serves its
  own league only, a file dated in the future is downloaded again; the body limit is tested on `HttpTransport`.
- Left for the daemon (M4): one refresh at a time and the 4-minute retry after a failure.
- `price_service` with a query or fragment is refused (it would be lost when the file name is joined).

