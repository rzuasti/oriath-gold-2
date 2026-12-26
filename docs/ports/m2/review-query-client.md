# M2 review before: query building and trade client

Review before ([porting process](../../plan.md#porting-process), step 2) and scope inventory (step 3) for the M2 units
"Query building" and "Trade client" (search, fetch, bulk exchange, rate limiter, leagues, trade data download). Input
for the design (step 4). No Rust code.

- Upstream: EE2 `a025aebe` (MIT); Kalandra `32381f70` (AGPL; only its query tests are in scope, decision 26).
- Scope: [port-scope](../../port-scope.md) "Query building and trade client (EE2)", Kalandra "Query tests", owner
  answers 8, 11, 12.
- Paths: EE2 paths under `ee2/renderer/` unless they start with `main/`; Kalandra paths under `kalandra/renderer/`.
  `trade/` = `src/web/price-check/trade/`.
- Date: 2026-12-26.

## 1. Files read

EE2 (`wc -l`):

| File | Lines | Read |
| --- | --- | --- |
| `trade/pathofexile-trade.ts` | 2,141 | all; tooltip part (1520–1928) skimmed (deferred) |
| `trade/pathofexile-bulk.ts` | 230 | all |
| `trade/trade-api.ts` | 132 | all |
| `trade/bulk-api.ts` | 116 | all |
| `trade/RateLimiter.ts` | 173 | all |
| `trade/common.ts` | 172 | all |
| `trade/Cache.ts` | 33 | all (deferred) |
| `trade/artificial-slowdown.ts` | 31 | all (dropped) |
| `trade/RateLimiterState.vue` | 116 | 30–70 (policy names) |
| `trade/TradeListing.vue` | 348 | 185–290 (search trigger, trade link) |
| `src/web/price-check/CheckedItem.vue` | 364 | 160–240 (when a search starts, bulk vs trade) |
| `src/web/price-check/PriceCheckWindow.vue` | 452 | 174–212 (config defaults) |
| `src/web/price-check/filters/interfaces.ts` | 235 | all (filter model the query reads) |
| `src/web/price-check/filters/create-item-filters.ts` | 720 | parts that set `trade`, search, rarity, corrupted, veiled, gems |
| `src/web/background/Leagues.ts` | 96 | all |
| `src/web/background/TradeData.ts` | 207 | all (fetch and refresh part is M2's) |
| `src/web/background/IPC.ts` | 94 | `proxy` (84–86) |
| `src/web/Config.ts` | 877 | `poeWebApi` (91–110), widget defaults, `apiLatencySeconds` upgrade (293–300) |
| `main/src/proxy.ts` | 93 | all |
| `specs/web/useTradeApi.test.ts` | 80 | all |
| `specs/web/price-check/trade/pathofexile-trade.test.ts` | 108 | all |
| `specs/docs/fetchResponses.json`, `fetchResponses2.json` | 3,251 + 622 | structure (23 listings) |
| `specs/helper.ts` | 151 | `createTestCreateOptions` |

Kalandra:

| File | Lines | Read |
| --- | --- | --- |
| `specs/web/price-check/trade/pathofexile-trade.test.ts` | 246 | all |
| `specs/web/price-check/trade/property-filters.test.ts` | 190 | all |
| `trade/RateLimiter.ts`, `trade/common.ts` | 229 + 258 | diffed against EE2 |
| `trade/pathofexile-trade.ts`, `pathofexile-bulk.ts`, `trade-api.ts` | 1,838 + 212 + 134 | diffed against EE2 |
| `trade/trade-response.ts`, `trade/prop-set.ts` | 49 + 32 | all |
| `src/web/background/Leagues.ts` | 83 | diffed against EE2 |
| Other trade specs (`RateLimiter.test.ts` 150, `rate-limits.test.ts` 290, `trade-response.test.ts` 131, `bulk-search.test.ts` 232, `useTradeApi.test.ts` 176, `useBulkApi.test.ts` 209, `leagues.test.ts` 145, `mageblood.test.ts` 293, `trade-data.test.ts` 213, …) | — | `describe`/`it` names only (out of scope, see §5) |

Also: `crates/core/src/data/trade.rs`, `crates/core/src/item.rs` (category enum), `data/items.ndjson` (categories,
`tradeTag`), `data/stats.ndjson` (refs the query uses).

## 2. Review before

Verdicts: **carry**, **drop**, **change** (carry the behaviour, change the shape).

### 2.1 Query building (`pathofexile-trade.ts` `createTradeRequest` and helpers, `pathofexile-bulk.ts` `createTradeRequest`)

#### Security

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| QS1 | The body is built by `propSet` with dot-path strings into an untyped object; any typo makes a key the site ignores (or rejects), e.g. `map_gold`, `twice_corrupted`, `ward` are missing from the declared `TradeRequest` type. | `pathofexile-trade.ts:286-385`, `602-878`, `981-1196` | change: typed request structs, `Option` fields skipped when `None`; serde builds the JSON. No string paths. |
| QS2 | Values from item text reach the body as numbers (rolls, levels, tiers) and strings (names, base types, `ultimatumHint`). JSON serialization escapes strings, so no injection; but non-finite numbers (`NaN` from a failed parse, `Infinity` from a `/0` roll) would serialize as `null` in JS. | `getMinMax` `1456-1466`; `1235-1243` | change: rolls are `f64` validated finite at filter creation; `serde_json` refuses non-finite floats, so the builder returns `QueryError` instead of sending `null`. |
| QS3 | `buildMageBloodNotFilter` throws on a user-reachable state (duplicates + checked kinds > 4) and on a non-Mageblood item; `createTradeRequest` throws on an unmapped category. Errors are strings shown in the UI. | `1183`, `2026-2030`, `650` | change: `QueryError` enum (`UnknownCategory`, `MagebloodTooManyLegacies`, …). |
| QS4 | Non-null assertions on data lookups: `pseudoStatByRef(...)!.trade.ids[Pseudo][0]`, `resolveFirstStatRef(...)!`, `stat.option!`, `stat.roll!`, `bounds!.max`, `sources[0].stat.stat.matchers`. A data refresh that renames a stat throws mid-build. | `888-890`, `911-912`, `931-939`, `941`, `967`, `1234-1236`, `2025`, `2109` | change: the refs the builder needs are resolved once into a `TradeQueryRefs` table at load (missing ref = load error, checked by a data test like M1's D11); `Option` on filter fields. |
| QS5 | Mageblood: `stats.filter(s => s.statRef.startsWith("Legacy of"))` adds the Legacy stats to the `and` group inside the not-filter builder, then the general loop adds them again (not removed) — duplicate filters, which can make the query "too complex" or wrong. Kalandra fixed it (`addedStats`). | `1187-1191`, `1200`, `2036-2104` | change: the builder consumes the Legacy stats once. |

#### Efficiency

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| QE1 | Stat lookups by string on every build (`#% increased effect`, `Adds # to # Fire/Cold/Lightning Damage`, the three empty-modifier pseudo stats, `Legacy of #` matchers). | `888`, `911`, `931-939`, `2109` | change: resolved once (see QS4). |
| QE2 | `INTERNAL_TRADE_IDS.includes(...)` linear scan per stat; internal filters are magic strings in `tradeId[0]`. | `1200`; `filters/interfaces.ts:158-193` | change: an enum in the filter model (see QD2). |
| QE3 | `elemental_dps` builds the id lists of all three elements every time, even for `Any`. | `922-965` | change: only for the chosen element; ids from the refs table. |

#### Design and separation of concerns

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| QD1 | The builder mutates its input: rewrites `filters.trade.listingType` (`onlineleague` → `securable` for search; `securable`/`available` → `online` for bulk). | `pathofexile-trade.ts:581-586`; `pathofexile-bulk.ts:144-152` | change: pure `fn(&ItemFilters, &[StatFilter], &Item, &refs) -> Result<SearchRequest, QueryError>`; listing type is an enum per endpoint (`SearchStatus`, `ExchangeStatus`) so the invalid case cannot exist. |
| QD2 | Item properties (DPS, AR, waystone props, magic rarity, Mageblood duplicates, empty modifier) travel as `StatFilter`s with fake trade ids (`"item.armour"`, …) and are switched on by string. Four ids (`item.has_elemental_*`) exist only as UI keys; `item.base_percentile` is dropped. | `885-1198`; `filters/interfaces.ts:158-190` | change: the filter model has a `PropertyFilter` kind (enum) next to real stat filters; the builder matches on it. Exact enum set comes from the filters design. |
| QD3 | Query reads the item for: `info.refName` (Mageblood check, trials area level by ascendancy points), `rarity` (mirrored/sanctified defaults), `category` (flask "Charge Recovery" not-filter). Reads data (stat refs) and `areaLevelByAscendancyPoints` from the filters module. | `759-787`, `845-878`, `905-918`, `1182` | carry, with the inputs explicit (see §4). |
| QD4 | `requestResults` mixes transport, cache, currency normalisation through prices (`usePoeninja`), display names (`CONVERT_CURRENCY` "G. chaos"), relative dates (luxon), tooltip parsing and `isMine`. | `1339-1454` | change: client returns raw typed listings; currency to divines is the estimator's (M3); display names and relative dates are the UI's (M4); tooltip deferred; `isMine` dropped (no account). |
| QD5 | Trade host chosen by language and realm from the config (`poeWebApi`, `getTradeEndpoint`). | `common.ts:7`; `Config.ts:91-110` | drop: one constant `https://www.pathofexile.com`. |
| QD6 | `nameToQuery` wraps name/type in `{discriminator, option}` when `filters.discriminator` is set — only for transfigured gems (PoE 1). Kalandra removed it. | `1509-1518`; `create-item-filters.ts:516` | drop (with transfigured gems; confirm with the filters review). |

#### Simplicity

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| QP1 | `CATEGORY_TO_TRADE_ID` holds PoE 1 and dead entries: `AbyssJewel`, `Claw`, `FishingRod`, `RuneDagger`, `ClusterJewel`, six Heist kinds, `Trinket`, `SanctumRelic`, `Tincture`, and `Waystone` (no item gets that category: PoE 2 waystones are `Map` in the data, mapped to `"map"`). The Rust `ItemCategory` uses the data's names (`ActiveSkillGem`, `SupportSkillGem`, `MetaSkillGem`, `Relic`, …) where EE2's enum has `SkillGem`/`SupportGem`/`MetaGem`. | `39-94` | change: a `match` on our `ItemCategory` returning `Option<&'static str>`, only for categories items have; a test lists every category and its id (or none) so a new category is a conscious choice. Open question QQ5 (`Map` → `"map"` or `"map.waystone"`). |
| QP2 | `TradePropType` (110 entries), `TradeNumberColors`, `DisplayItem*`, `FetchResultExtended` are tooltip-only. | `127-261`, `403-549` | defer (tooltip). |
| QP3 | Commented-out PoE 1 code: influences, base percentile, tradeId overrides, `option` in values. `TOTAL_MODS_TEXT.TOTAL_MODIFIERS` unused. | `105-112`, `969-980`, `1202-1215`, `1478-1497`, `102` | drop. |
| QP4 | `twice_corrupted` option sent for corrupted-once items; not in the declared type; Kalandra removed it. | `816-827` | open question QQ3 (verify by hand against the site). |
| QP5 | `rarity.option = "nonunique"` when the rarity filter is disabled; Kalandra sends the value as is. | `656-662` | carry EE2; flag for the filters review (depends on how rarity filters are built). |
| QP6 | Waystone property filters send only `min` (`FIXME: should also 100% include *.max`); Kalandra sends both through one table. | `1130-1179` | change: one table `PropertyFilter → (group, key)` sending min and max; Kalandra's property-filters test expects max (QQ1). |
| QP7 | The equipment property cases are 12 copies of the same min/max block. | `981-1125` | change: same table as QP6. |
| QP8 | `filters.trade.listed` (indexed-age filter) only set by a UI dropdown; default `null`. `collapseListings` "app" vs "api". | `618-624`, `610-616` | drop `listed` (owner Q8: fixed to default); collapse = config key "collapse by account" (QQ8). |
| QP9 | `buildMageBloodNotFilter`: `dupCount === 0` checked twice (second unreachable); "hard case" `dupCount === 2` falls through to the same return; `countFilter` typed inline twice. | `2043-2071`, `2125-2134`, `1986-2002` | change: one decision table by (known, duplicates); keep the queries it produces. |
| QP10 | "Only affects Passives in # Ring" count group: `bounds.max` = ring count. The stat exists in PoE 2 data (radius jewels). | `1233-1251` | carry, with `Option` instead of `!`. |
| QP11 | Unrevealed (veiled) count added as a pseudo stat with a fabricated `StatFilter`. | `1265-1288` | change: push the trade filter directly; keep "count 0 → no stat filter, `veiled=true` still set" (EE2 test). |

#### Scope

| # | Finding | Verdict |
| --- | --- | --- |
| QC1 | In scope and needed: status/name/type/category, type/equipment/req/map/misc/trade filter groups, internal property filters, empty-modifier count, flask not-filter, elemental not-group, not-group, count groups for multi-id stats, Mageblood, unrevealed count, trials (`ultimatum_hint`, `area_level` by ascendancy points), logbook area level. | carry |
| QC2 | Out of scope: heist (`heistWingsRevealed`, `sentinelCharge` exist only in the filter model, never queried), discriminator (QD6), `listed`, tooltip and its types. | drop / defer |
| QC3 | Kalandra's `property-filters.test.ts` tests Kalandra behaviour that EE2 lacks (waystone `max`, `map_gold`, Monster Rarity/Effectiveness ids) and uses Kalandra's `RareMap`/`RareMapFakeAllProps` text, which differs from EE2's fixtures of the same name. | QQ1 |

### 2.2 Trade client, rate limiter, bulk, leagues, trade data

#### Security (everything the site sends is untrusted)

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| TS1 | League id from the config goes into the URL path unencoded (`/api/trade2/search/${leagueId}`, `/exchange/${leagueId}`). League ids have spaces and parentheses (`Fate of the Vaal`, private `… (PL123)`); the browser's `fetch` happened to encode spaces. | `pathofexile-trade.ts:1310`; `pathofexile-bulk.ts:79` | change: build URLs with `url::Url` and `path_segments_mut().push(league)` (percent-encodes `/`, `?`, `#`). |
| TS2 | The fetch URL is built from untrusted ids of the search response: `/fetch/${ids.join(",")}?query=${queryId}`. An id with `/`, `?`, `#`, `,` or `..` changes the request. | `1353-1355` | change: accept ids and the query id only if `[0-9A-Za-z]{1,128}` (observed: 64 hex chars for listings, short alnum for query ids); drop others with a `warn`; build with `Url` (`query_pairs_mut`). |
| TS3 | Responses are `as`-cast JSON: no validation, `result.listing.price.currency in CONVERT_CURRENCY` mutates the response, `offers[offer]` indexed blindly, `/ item.amount` divides by a possibly 0 amount (sort gets `NaN`/`Infinity`). An HTML answer (Cloudflare, maintenance) makes `response.json()` throw a generic error; Kalandra added `readTradeData` for it. | `1322-1327`, `1358-1365`, `1383-1394`; `pathofexile-bulk.ts:91-96`, `118-120`, `186-210` | change: serde structs with only the fields used, unknown fields ignored, required fields missing = `TradeError::BadResponse`; non-JSON body = `TradeError::NotJson { status }`; `{error:{code,message}}` = `TradeError::Site { status, code, message }`; bulk offers with `item.amount == 0` or not exactly one offer are skipped; prices `amount <= 0` or non-finite kept but marked unpriced for the estimator. |
| TS4 | No response size limit, no timeouts (Electron `net.request` defaults). | `main/src/proxy.ts:46-76` | change: connect timeout (e.g. 5 s), total per request (e.g. 15 s); body capped (e.g. 4 MiB for search/fetch/exchange/leagues, 8 MiB for `data/stats` ≈ 1 MB today). |
| TS5 | Electron's proxy sends session cookies (`useSessionCookies: true`): a `POESESSID` from the built-in browser's sign-in rides along. It also forwards every renderer header except `sec-*`, `host`, `origin`, `content-length`. | `main/src/proxy.ts:34-55` | drop: no sign-in (decision 9). No `POESESSID`, nothing read from a browser. Cookie jar: QQ12. Only `Accept`, `Content-Type`, `User-Agent` sent. |
| TS6 | User-Agent is Electron's `app.userAgentFallback` (a Chrome UA). | `main/src/proxy.ts:51` | change: `oriath-gold/<version> (+https://github.com/rzuasti/oriath-gold-2)` (architecture "Trade site"). |
| TS7 | Redirects followed by default (Electron `net`, browser `fetch`); a redirect could leave the trade host. | `main/src/proxy.ts:46` | change: `reqwest::redirect::Policy::none()`; a 3xx is `TradeError::UnexpectedStatus`. |
| TS8 | Rate-limit headers parsed without validation: a missing `x-rate-limit-<rule>` gives `Number(undefined)` = `NaN` → `available` = `NaN` → `isFullyUtilized` true → `await this.stack[0].promise` on an empty stack throws (`TypeError`) or blocks; mismatched limit/state counts index `undefined`; rule names from the response go into header names unchecked (`Headers.get` throws on invalid names). | `common.ts:63-95`; `RateLimiter.ts:21-23` | change: strict parser (`rule` matches `[A-Za-z0-9_-]+`; each entry `u32:u32:u32`, max > 0, window > 0; limit and state lists of equal length); an unreadable rule is skipped and logged once; if any rule was skipped, no existing rule is removed (Kalandra's rule). |
| TS9 | `Retry-After` ignored; the third field of `-State` (seconds of an active restriction) ignored; the third field of the limit (penalty seconds) ignored. On a 429 the site's JSON error message ("Rate limit exceeded") is thrown as text; the next request is sent as soon as the local window allows — straight into the penalty. Violates the project rule. Kalandra fixed it (restriction per limiter). | `common.ts:59-148`; `pathofexile-trade.ts:1322-1324` | change: see §6.2 (restriction until `now + max(Retry-After, state restriction)` per policy; no automatic retry; `TradeError::RateLimited { until }`). |
| TS10 | Leagues and trade-data downloads bypass the rate limiter and never read its headers. | `Leagues.ts:52-56`; `TradeData.ts:52-58`, `102-108` | change: every request goes through the limiter (policy learned from its response). |
| TS11 | Leagues error text is `JSON.stringify(response.headers)` — every response header (incl. `set-cookie`) into the UI and logs. | `Leagues.ts:55-56` | drop: status code only. |
| TS12 | Fetch responses carry third-party data: account names, `hideout_token` (2 of 23 listings in EE2's fixture), stash names. EE2's fixture keeps real account names; Kalandra's copy scrubs them (`Seller01#0001`). | `specs/docs/fetchResponses.json` | change: never log listings above `debug`; never log `hideout_token`; recorded fixtures scrubbed (account names, character names, tokens) by the recording tool. |
| TS13 | `requestResults` ignores HTTP status when the body parses: a 4xx/5xx JSON without `error` is treated as data. | `1358-1365` | change: non-2xx is an error even with a JSON body (Kalandra `trade-response.ts:42-47`). |

#### Efficiency

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| TE1 | One `setTimeout` per counted request (`ResourceHandle`) to release it; queues wait on the oldest handle's promise and re-check. | `RateLimiter.ts:33-41`, `143-173` | change: per rule a `VecDeque<SystemTime>` of send times, pruned on each check; waiters sleep until the computed instant. No timers per hit. |
| TE2 | `estimateTime` simulates the limiter for `preventQueueCreation` on every search (two simulations per target). | `RateLimiter.ts:68-116`; `common.ts:150-172` | change: the limiter answers "earliest send time for n requests of policy P" directly from its queues (same algorithm, one pass). |
| TE3 | Fetch: the first two pages (20 ids) in parallel, then one page at a time while fewer than 10 grouped rows or fewer than 7 rows listed ≤ 2 times, up to 100 ids. `groupedResults` is recomputed (O(n²) `find`) on each step and via recursion. | `trade-api.ts:13-15`, `23-49`, `74-125` | carry the rule; iterate, group incrementally. |
| TE4 | Every fetched listing is turned into a tooltip (`parseFetchResult`) and its currency converted, even if never shown. | `1374-1453` | drop (tooltip deferred; conversion in M3). |
| TE5 | Trade data (`data/items` ≈ 0.2 MB, `data/stats` ≈ 1 MB) re-downloaded every 2 h while used, never stored; replaced only if both lists grew. | `TradeData.ts:5-8`, `137-196` | change: stored on disk (`$XDG_CACHE_HOME/oriath-gold/trade-{items,stats}.json`), loaded at daemon start, refreshed in the background when older than a set age (QQ10). |
| TE6 | Leagues fetched on every app start, no cache. | `Leagues.ts:46-79` | change: once per daemon start (and on demand); not on each check. |
| TE7 | Result cache (5 min TTL, sha1 of the JSON body) saves repeated searches. | `Cache.ts`; `1299`, `1348` | defer (port-scope). Note: without it, re-checking the same item costs a full search again. |

#### Design and separation of concerns

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| TD1 | Rate limiters are global Vue-reactive singletons (`RATE_LIMIT_RULES`), read by a UI component. | `common.ts:51-57`; `RateLimiterState.vue:41-60` | change: one `RateLimiter` owned by the client; `snapshot()` for the UI (rules, hits, restricted until, queue length). |
| TD2 | Limiters keyed by endpoint kind (SEARCH, EXCHANGE, FETCH); `X-Rate-Limit-Policy` ignored. Policies seen: `trade-search-request-limit`, `trade-exchange-request-limit`, `trade-fetch-request-limit`; rules `Ip`, `Account` (and `client` per GGG docs). | `common.ts:51-57`; `RateLimiterState.vue:43-52` | change: state keyed by policy name from the header; an `Endpoint → policy` map learned from responses (and persisted). Data/leagues endpoints get their own policies the same way. |
| TD3 | A limiter is identified by `(max, window)` only; two rules with equal numbers (e.g. `Ip 3:5` and `Account 3:5`) share one limiter. Harmless (both count the same requests) but obscures state. | `RateLimiter.ts:118-120`; `common.ts:97-147` | change: key by `(rule name, window)`; a changed `max` for the same key updates in place and keeps its hits. |
| TD4 | Window padded by `apiLatencySeconds` (default 2, UI range 0.5–10) read from the widget config inside header parsing. | `common.ts:81-93`; `PriceCheckWindow.vue:187`; `settings-price-check.vue:365-377` | change: constant `WINDOW_MARGIN = 2 s` (owner Q8: fixed to upstream default). |
| TD5 | Starting state: each endpoint seeded with `1 request / 5 s` before any headers. | `common.ts:51-54` | change (owner Q12): no seeded rule; with no known rules for an endpoint, one request in flight at a time until a response with headers arrives. |
| TD6 | `preventQueueCreation`: before a search, if 1 search + 1 fetch would wait ≥ 1.5 s (and the wait is caused by state, not by the request count alone), throws "Retry after N seconds" instead of queueing. Fetches after the first are queued without this check; exchange checks only itself. | `common.ts:150-172`; `pathofexile-trade.ts:1302-1305`; `pathofexile-bulk.ts:74` | change: `TradeError::RateLimited { until }` from the limiter, same 1.5 s threshold (QQ4). |
| TD7 | Search cancellation by a `searchId` counter compared after each await; stale errors still overwrite the newer search's error in EE2 (Kalandra fixed). | `trade-api.ts:51-129` | change: one search task per check; a new check or a hide aborts the old task (tokio `JoinHandle::abort` / cancellation token). Aborted requests still count against the limiter (they were sent). |
| TD8 | `RateLimiter.destroy` rejects the oldest handle; awaiters catch the error by message text and retry; `rl.wait()` promises in `waitMulti` are not awaited (unhandled rejection after destroy — Kalandra fixed). | `RateLimiter.ts:43-66`, `130-136` | change: no destroy; rules are data replaced under one lock. |
| TD9 | Errors are strings, matched by prefix in the UI (`"Query is too complex."`). | `trade-api.ts:126-128`; `TradeListing.vue` `errorFix` | change: `TradeError` enum; `Site { code, message }` keeps the site's text; the UI words it. |
| TD10 | Leagues: if the saved league is not listed and not private, silently switches the config to the 3rd listed league (`TMP_CHALLENGE = 2`) or the 1st. Private = `(PL\d+)$` or contains "Ruthless". | `Leagues.ts:62-73`, `91-96` | change: never rewrite the config; report "league not listed" (QQ9). |
| TD11 | Trade data fetch and refresh timers live in a Vue global composable in the renderer. | `TradeData.ts:30-207` | change: the app's worker owns download/refresh; `og-core` keeps the pure `TradeData::from_api` (M1). |
| TD12 | Bulk UI does lazy per-currency second searches and fixes totals after the fact ("best guess"). | `bulk-api.ts:70-113`; `pathofexile-bulk.ts:212-226` | carry the first (optimistic) search and the split by currency; lazy tabs are M4 UI. |

#### Simplicity

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| TP1 | `Account` type (`name`, `lastCharacterName`, `online.status`); `isMine` compares to `AppConfig().accountName` (empty without sign-in). `lastCharacterName` is absent from every listing in EE2's fixture. | `common.ts:9-15`; `1440-1443` | drop `isMine`; keep `account.name` (estimator groups by seller) and `online` status; `lastCharacterName` optional. |
| TP2 | `TradeResponse<T>` union with `error?: null`. | `common.ts:17-24` | change: decode `ErrorBody` first, then `T`. |
| TP3 | `apiToSatisfySearch` special-cases `DivinationCard` and `Map` stack size (PoE 1; PoE 2 waystones do not stack). | `common.ts:35-42` | drop the special case; keep "any enabled stat → search; else `tradeTag` → exchange; else search". |
| TP4 | `Cache.deriveTtl` returns 0 when there are no limiters — never true. | `Cache.ts:30-32` | defer with the cache. |
| TP5 | `artificialSlowdown` delays showing results (UI). | `artificial-slowdown.ts` | drop. |
| TP6 | `estimateTime(…, ignoreState)` exists only to ignore waits that no clean state could avoid. | `RateLimiter.ts:68-116`; `common.ts:155-163` | change: "would the request wait only because of recorded hits/restrictions?" from the limiter directly. |
| TP7 | `exalted` loaded-on-demand and `divine` "chaosIsLoaded" heuristics in bulk are named after the wrong currency and depend on 100 = first page. | `pathofexile-bulk.ts:195-226` | carry the behaviour with plain names; test it (we write the tests). |

#### Scope

| # | Finding | Verdict |
| --- | --- | --- |
| TC1 | Search, fetch, exchange, leagues, data downloads, limiter: in scope. | carry |
| TC2 | Sign-in, account, `isMine`, realm/language hosts, Electron proxy, Vue state, cache, slowdown, tooltip. | drop / defer per port-scope |
| TC3 | Persisting limiter state across restarts and following `Retry-After`/restrictions are new (not in EE2): required by the plan and CLAUDE.md. | add (own design and tests) |

## 3. Feature inventory

| Feature | Upstream | Port-scope row | Verdict | Note |
| --- | --- | --- | --- | --- |
| Category → trade id | `pathofexile-trade.ts:39-94` | Trade ids and constants | port | Our enum; PoE 1 entries dropped (QP1) |
| Empty-modifier pseudo ids | `96-103` | same | port | `TOTAL_MODIFIERS` dropped |
| `CONVERT_CURRENCY` display names | `114-125` | same | defer to M4 | Display only; trade tags stay raw in `Listing` |
| Request types | `263-385` | Request and response types | port | Typed; see §6.1 |
| Search/fetch response types | `387-392`, `423-486` | same | port (subset) | Only fields used (§6.1); tooltip fields deferred |
| Status, currency, collapse | `581-624` | Query: status, name, type | port | `listed` dropped (Q8) |
| Name / type / category, relaxed search | `626-652` | same | port | Discriminator dropped (QD6) |
| Rarity, foil | `654-662` | Query: property filters | port | QP5 |
| Item level, req level, quality, rune sockets | `664-707` | same | port | |
| Waystone tier | `713-724` | same | port | |
| Ultimatum hint, area level, ascendancy points | `726-787` | Query: property filters, PoE 1 / not MVP (trials part) | port | Trials (Q13) |
| Gem level, gem sockets | `735-756` | Query: property filters | port gem level; drop gem sockets | `socketNumber` is PoE 1 gem sockets (confirm with filters review) |
| Unidentified, unidentified tier | `789-803` | same | port | |
| Corrupted, twice corrupted, fractured, mirrored, sanctified | `805-878` | same | port; `twice_corrupted` QQ3 | Defaults depend on rarity |
| Empty-modifier count group | `885-904` | Query: internal stats | port | |
| Flask Charge Recovery not-filter | `905-918` | same | port | Flasks are magic items |
| Property filters (AR/EV/ES/ward/block/DPS/pDPS/eDPS/crit/APS/spirit/reload) | `981-1125` | same | port | One table (QP7) |
| Elemental not-group | `922-965` | same | port | |
| Magic rarity filter | `1126-1128` | same | port | |
| Waystone properties | `1130-1179` | same | port | min + max (QQ1) |
| Mageblood duplicates | `1180-1196`, `1930-2135` | Mageblood not-filter | port | Fix QS5 |
| Not-group, count groups, and-group | `1217-1263` | Query: stat groups | port | |
| Ring-count group | `1233-1251` | same | port | QP10 |
| Unrevealed modifiers | `1265-1288` | Query glue | port | |
| Search request + error | `1295-1337` | Search and fetch | port | Through the limiter |
| Fetch in pages of 10 | `1339-1372` | same | port | `null` entries are gone listings: dropped |
| Listing → pricing result | `1374-1453` | same / Listing tooltip | port raw fields; defer display | §6.1 |
| `getMinMax` (trade-inverted rolls) | `1456-1466` | same | port | Swap min/max and negate when `tradeInvert` |
| `tradeIdToQuery` (`id|option`) | `1468-1507` | same | port | |
| Listing tooltip | `1520-1928` | Listing tooltip | defer | |
| Bulk request/response, split by `have` | `pathofexile-bulk.ts` | Bulk exchange | port | Cache dropped/deferred |
| Fetch paging rule, grouping | `trade-api.ts` | Search orchestration | port | |
| `have` lists per core currency | `bulk-api.ts:28-43` | same | port | |
| Lazy bulk tabs, Vue state | `bulk-api.ts:70-113` | Search orchestration, Vue | drop (M4 may want lazy tabs) | |
| Rate limiter | `RateLimiter.ts`, `common.ts:51-172` | Rate limiter | port (redesign) | §6.2 |
| Search kind (bulk vs trade) | `common.ts:26-49` | Search kind | port | TP3 |
| Account | `common.ts:9-15` | Account type | drop | |
| Cache | `Cache.ts` | Result cache | defer | |
| Artificial slowdown | `artificial-slowdown.ts` | Artificial slowdown | drop | |
| Leagues fetch | `Leagues.ts:46-79` | Leagues | port | Validate the configured league (QQ9) |
| Leagues Vue state, fallback | `Leagues.ts:21-45`, `62-73` | Leagues, Vue state | drop | |
| Trade data download/refresh | `TradeData.ts:45-196` | Trade-site data fallback (game data table) | port (app side) | Pure parse exists in `data/trade.rs` |
| Auto-search rule (`smartInitialSearch`) | `CheckedItem.vue:183-198` | not listed (Vue) | QQ7 | Decides how many requests a key press costs |
| Trade link (open in browser) | `TradeListing.vue:200-204` | not listed | M4 task | Needs the same URL encoding (TS1) |

### Open questions for the owner

| # | Question | Proposal |
| --- | --- | --- |
| QQ1 | Kalandra's `property-filters.test.ts` (Q11) expects Kalandra behaviour EE2 lacks: waystone properties sent with `max`, `map_gold`, Monster Rarity/Effectiveness mapped to `map_rare_monsters`/`map_magic_monsters`; it uses Kalandra's `RareMap`/`RareMapFakeAllProps` texts (different from EE2's). Adopt those behaviours with the tests? | Adopt min + max (fixes EE2's FIXME); add Kalandra's two waystone texts as new fixtures; the Monster Rarity mapping goes to the filters review (`maps.ts`); skip `map_gold` (the parser reads no gold line) |
| QQ2 | Kalandra's `pathofexile-trade.test.ts` has no query-building cases: 12 tooltip cases (deferred) and one `requestResults` case (gone and unreadable listings). Port-scope's "436 lines of query tests" is effectively `property-filters.test.ts` (12 cases) plus one fetch case. Enough, with our own cases from hand-recorded requests? | Yes: port the fetch case (gone listings dropped, a broken listing kept without display data), the 12 property cases, EE2's 2 unrevealed cases; write builder cases per item kind from requests recorded by hand |
| QQ3 | `twice_corrupted` (EE2 sends `false` for once-corrupted items; Kalandra removed it). | Check one live search by hand; keep only if the site honours it |
| QQ4 | When a search would wait ≥ 1.5 s, EE2 refuses and shows "Retry after N s" instead of queueing; fetch pages after the first queue silently. Keep? | Keep: search refuses with `RateLimited { until }` (the M4 countdown state); fetch pages queue, but the orchestration stops fetching more pages once a page would wait > 1.5 s and returns what it has |
| QQ5 | Waystone relaxed (category) search sends `map` (EE2: `ItemCategory.Map → "map"`, the parent category); `map.waystone` exists on the site but no item reaches it. | Send `map.waystone` for waystones (`Map` category in PoE 2 data is only waystones); verify by hand |
| QQ6 | Port Kalandra's other trade specs (`RateLimiter.test.ts`, `rate-limits.test.ts`, `trade-response.test.ts`, `bulk-search.test.ts`, `useTradeApi.test.ts`, `leagues.test.ts`, `mageblood.test.ts`) as cases? They are AGPL and outside decision 26, but cover exactly the untested EE2 parts and the header format. | Write our own tests; use their case lists (names) as a checklist only. Ask whether `mageblood.test.ts` (query output for Mageblood) may be ported with the Mageblood unit |
| QQ7 | Auto-search: EE2 searches at once only for uniques, unidentified/veiled items, charms and items without a trade category; rares and magic items wait for a click. Kalandra searches at once when the estimate is on. Headless `check` always searches. For the overlay? | Search at once for every kind (the estimate needs listings); M4 decides the panel; record as a decision |
| QQ8 | Config key "collapse by account" (Q8): EE2's setting picks `api` (site collapses one listing per account; default) or `app` (local grouping). EE2 groups locally in both cases. | Key `collapse_by_account = true` → send `collapse`; always group locally as EE2 does |
| QQ9 | Configured league not in the site's list: EE2 silently switches to the 3rd listed league. | Keep the configured league; log a warning and report it in `check --json`; private leagues (`(PL…)`) are never flagged |
| QQ10 | Trade data (`data/items`, `data/stats`) refresh: EE2 every 2 h while used, in memory. | Disk cache; download at daemon start when older than 24 h or after a data sync, through the limiter; keep the old lists if a download fails or a list shrinks |
| QQ11 | How many listings per check: EE2 fetches 20, then 10 more at a time until 10 rows (7 listed ≤ 2 times) or 100. Kalandra's estimator uses all fetched listings plus `total`. | Keep EE2's rule (1 search + 2–10 fetches) |
| QQ12 | Cookies: EE2 keeps the site's session cookies (Cloudflare `__cf_bm` etc.). With none, Cloudflare might challenge (HTML answer). | No cookie jar at first; `TradeError::NotJson { status }` reports a challenge; revisit if "Confirm fetch and exchange work without sign-in" fails |
| QQ13 | Listing type: EE2 default `securable` (instant buyout) for searches; exchange always `online`. | Fixed (Q8): `securable` for search, `online` for exchange |

## 4. Interfaces needed

### 4.1 From the filter model (`og_core::filters`)

The builder reads only these; names are placeholders for the filters design.

```rust
pub struct ItemFilters {
    pub search: SearchFilter,                    // the active one: exact, or relaxed when enabled
    // SearchFilter { name: Option<String>, base_type: Option<String>, category: Option<ItemCategory> }
    //   (EE2: searchExact / searchRelaxed{disabled}; name/nameTrade and baseType/baseTypeTrade collapse to one
    //    each, English only)
    pub rarity: Option<Toggle<RarityOption>>,    // Normal | Magic | NonUnique | …; disabled → "nonunique" (QP5)
    pub foil: Option<Toggle<()>>,
    pub item_level: Option<NumericFilter>,       // value (min), max, disabled
    pub required_level: Option<NumericFilter>,   // sent as req lvl max
    pub quality: Option<NumericFilter>,          // min
    pub rune_sockets: Option<NumericFilter>,     // min
    pub map_tier: Option<NumericFilter>,         // min = max = value
    pub ultimatum_hint: Option<Toggle<UltimatumHint>>,
    pub gem_level: Option<NumericFilter>,        // min, optional max
    pub area_level: Option<NumericFilter>,
    pub ascendancy_points: Option<NumericFilter>,// with item ref name → area level (filters' table)
    pub unidentified: Option<Toggle<()>>,
    pub unidentified_tier: Option<Toggle<u32>>,
    pub corrupted: Option<CorruptedFilter>,      // value, twice, exact
    pub fractured: Option<bool>,                 // Some(false) → fractured_item=false
    pub mirrored: Option<Toggle<()>>,            // None vs disabled matter (EE2 860-878)
    pub sanctified: Option<Toggle<()>>,
    pub unrevealed: Option<Toggle<u32>>,         // EE2 `veiled`: count of unrevealed modifiers
    pub stack_size: Option<NumericFilter>,       // exchange `minimum`
    pub trade: TradeOptions,                     // league, currency (Option<String>), collapse: bool
}

pub struct StatFilter {
    pub kind: StatFilterKind,                    // Trade { ids: Vec<String> } | Property(PropertyFilter)
    pub roll: Option<Roll>,                      // min, max (Option<f64>), trade_invert, bounds (ring count)
    pub option: Option<u32>,                     // appended as `id|option`; elemental choice; empty-mod kind
    pub not: bool,
    pub disabled: bool,
    pub stat_ref: &'static str,                  // only for: Legacy of #, Charge Recovery, ring count; else unused
    pub legacy_matchers: …,                      // Mageblood "hard case" needs the Legacy stat's matcher values
}
pub enum PropertyFilter {                        // EE2 INTERNAL_TRADE_IDS in use
    Armour, Evasion, EnergyShield, Ward, Block, TotalDps, PhysicalDps, ElementalDps, Crit, Aps, Spirit, ReloadTime,
    EmptyModifier, MagicRarity, MapRevives, MapPackSize, MapMagicMonsters, MapRareMonsters, MapDropChance,
    MapItemRarity, MapGold, MageBloodDuplicates,
}
```

- Builder order matters for parity with recorded requests: `and` group first (index 0), then groups in the order
  EE2 pushes them (empty-modifier count, flask not, elemental not, Mageblood count, not group at first `not` stat,
  ring count, multi-id counts).
- `disabled` is sent on `count`/`not` groups and on each stat entry (the site ignores disabled entries); property
  filters that are disabled are not sent at all.

### 4.2 From the item model (`og_core::item::Item`)

| Field | Use |
| --- | --- |
| `base.ref_name` | Mageblood check; trials area level by ascendancy points |
| `rarity` | mirrored/sanctified `false` defaults for Normal/Magic/Rare |
| `category` | flask Charge Recovery not-filter; search kind |
| `base.trade_tag` (new field, M1 design said "M2 adds it"; 640 records) | exchange `want`; search kind |
| `base.ref_name` for currencies | `have` list override (Exalted/Chaos/Divine Orb) |

### 4.3 From game data

`TradeQueryRefs`, resolved once at load: pseudo ids of `# Empty Modifiers`, `# Empty Prefix Modifiers`,
`# Empty Suffix Modifiers`; explicit id of `#% increased effect`; all ids of `Adds # to # Fire/Cold/Lightning Damage`;
`Legacy of #` trade id and matcher values. A data test fails if any is missing.

## 5. Upstream tests and fixtures

### EE2

| Spec | `describe` / `it` | Cases | Scope |
| --- | --- | --- | --- |
| `specs/web/useTradeApi.test.ts` (80) | `useTradeApi`: "initializes error and results as empty"; "when trade request throws, error is set"; `it.each` "when result list has N result(s), requestResults is called M time(s)" for (1,1), (10,1), (11,2), (20,2), (21,3) | 7 | in scope (orchestration): the each-table becomes a paging test with a fake transport; the 21 → 3 case relies on grouping of identical empty results; the two state cases become error-propagation tests |
| `specs/web/price-check/trade/pathofexile-trade.test.ts` (108) | "pathofexile-trade tooltip parsing": "preserves affix tiers…", "reuses the same affix tier for hybrid…", "can do many tiers to one mod", "can do many mods from one tier" | 4 | defer (tooltip) |
| same | "unrevealed mods count": "uses the count shown in the filter" (HeartOfTheWell, count 5 → set 2 → `{min: 2}`, `veiled: "true"`); "drops the count when it is 0" | 2 | in scope (query) |

### Kalandra (Q11)

| Spec | `describe` / `it` | Cases | Scope |
| --- | --- | --- | --- |
| `specs/web/price-check/trade/pathofexile-trade.test.ts` (246) | "pathofexile-trade tooltip parsing" (4, same as EE2); "parseFetchResult": titles, total DPS order, armour defence, corrupted tag, `it.each` 4 tag cases | 12 | defer (tooltip) |
| same | "requestResults with a listing it cannot read": "keeps the listing without its tooltip, logs the error and drops gone listings" | 1 | in scope (fetch decoding): adapt — `null` dropped, a listing whose mods fail to decode is kept with its price |
| `specs/web/price-check/trade/property-filters.test.ts` (190) | "the item property filters of a trade search": body armour AR; crossbow dps/edps/pdps/aps/crit/reload; sceptre spirit; waystone properties (RareMap, RareMapFakeAllProps); Monster Rarity/Effectiveness ids; user max on AR; user max on every waystone property; disabled properties not sent; `it.each` elemental not-group ×3; "Any" leaves out only `implicit.stat_3663551379` | 12 | in scope (QQ1 for the Kalandra-only behaviour) |

Fixture items used: `HeartOfTheWell`, `ArmourHighValueRareItem`, `ItemAllTheModifierTypes`, `SpectreIncSpirit` (same text
in EE2 and Kalandra; already in `crates/core/tests/fixtures/items.rs`); `RareMap`, `RareMapFakeAllProps` (Kalandra's
text differs from EE2's; the Rust fixtures hold EE2's).

Not in scope (names read, AGPL, QQ6; counts are `it`/`it.each` entries): `RateLimiter.test.ts` (10),
`rate-limits.test.ts` (13), `trade-response.test.ts` (10), `bulk-search.test.ts` (5), `useTradeApi.test.ts` (7),
`useBulkApi.test.ts` (8), `leagues.test.ts` (9), `mageblood.test.ts` (13), `trade-data.test.ts` (10),
`forget-results.test.ts`, `Cache.test.ts`, `listing-*.test.ts`, `trade-links.test.ts`, `initial-search.test.ts`.

### Replay fixtures

- `specs/docs/fetchResponses.json`: one fetch body `{result: [21 listings]}` (Rare 13, Magic 7, Unique 1 …); prices in
  `alch`, `regal`, `exalted`, `vaal`, `divine`, `transmute`; every listing has `fee`, `method`, `stash`,
  `account.{name, online}` (no `lastCharacterName`), 2 have `hideout_token`. `fetchResponses2.json`: a bare array of 2
  listings (not a response shape). Kalandra's copy is identical but with scrubbed account names — use that one
  (scrubbed), or scrub EE2's.
- No recorded search, exchange, leagues response or response headers exist upstream. Needed (recorded by hand, one at a
  time, scrubbed): a search body + response + headers per MVP kind; one fetch page with headers; one exchange; leagues;
  a 429 with `Retry-After`; an HTML (Cloudflare) answer; an `{error}` answer ("Query is too complex.").
- `crates/core/tests/fixtures/trade/{items,stats}.json` (M1) cover `data/*`.

## 6. Notes for the Rust design

### 6.1 Request and response types (`og_core::trade`)

```rust
// POST /api/trade2/search/{league}
#[derive(Serialize)] pub struct SearchRequest { query: Query, sort: Sort /* {"price":"asc"} */ }
#[derive(Serialize)] pub struct Query {
    status: StatusOption,                        // {"option": "securable"|"available"|"online"|"any"}
    #[serde(skip_serializing_if = "Option::is_none")] name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] r#type: Option<String>,
    stats: Vec<StatGroup>,                       // [0] is always the "and" group
    filters: Filters,                            // groups below, each `{ "filters": { … } }`, skipped when empty
}
pub struct Filters { type_filters, equipment_filters, req_filters, map_filters, misc_filters, trade_filters }
// type: rarity{option}, category{option}, ilvl, quality
// equipment: ar ev es ward block dps pdps edps crit aps spirit reload_time rune_sockets
// req: lvl (max)            map: map_tier map_revives map_packsize map_magic_monsters map_rare_monsters map_bonus
//                                map_iir map_gold ultimatum_hint{option}
// misc: area_level gem_level identified corrupted twice_corrupted? fractured_item mirrored sanctified
//       unidentified_tier veiled        trade: price{option}, collapse{option}
pub struct Range { #[skip none] min: Option<f64>, #[skip none] max: Option<f64> }
pub struct OptionValue { option: &'static str | String }      // booleans as "true"/"false" strings
pub struct StatGroup { r#type: GroupType /* and|not|count */, value: Option<Range>, filters: Vec<StatEntry>,
                       disabled: Option<bool> }
pub struct StatEntry { id: String /* "explicit.stat_…" or "…|option" */, value: Option<Range>, disabled: Option<bool> }

#[derive(Deserialize)] pub struct SearchResponse { id: String, result: Vec<String>, total: u32,
                                                    #[serde(default)] inexact: bool }

// GET /api/trade2/fetch/{id,…≤10}?query={id}
#[derive(Deserialize)] struct FetchResponse { result: Vec<Option<RawListing>> }   // null = gone
pub struct Listing {                             // what the estimator (M3) and the panel need
    pub id: String,
    pub price: Option<Price>,                    // { amount: f64, currency: String (trade tag) }
    pub indexed: String,                         // RFC 3339; parsed where needed (no new date crate unless needed)
    pub account: String,
    pub online: Online,                          // Offline | Online | Afk
    pub instant_buyout: bool,                    // listing.fee present
    pub stack_size: Option<u32>,
    pub item_level: Option<u32>, pub corrupted: bool, pub gone: bool,
    // properties quality / gem level only if M4 needs them; the raw item JSON is not kept (tooltip deferred)
}

// POST /api/trade2/exchange/{league}
#[derive(Serialize)] pub struct ExchangeRequest { engine: "new", query: ExchangeQuery { status, have: Vec<String>,
                                                   want: Vec<String>, minimum: Option<u32> }, sort: {"have":"asc"} }
#[derive(Deserialize)] struct ExchangeResponse { id: String, total: u32, result: HashMap<String, ExchangeListing> }
pub struct Offer { pub currency: String, pub amount: f64, pub items: f64, pub stock: u32 }   // from offers[0]

// GET /api/trade2/data/leagues → { result: [{ id, realm, text }] }
#[derive(Deserialize)] struct ErrorBody { error: SiteError { code: u32, message: String } }
```

- Bodies are serialized once; the exact JSON is what fixtures compare (stable field order = struct order).
- URLs: `Url::parse("https://www.pathofexile.com")` + `path_segments_mut()`; ids validated (TS2).
- Headers sent: `Accept: application/json`, `Content-Type: application/json` (POST), `User-Agent` (TS6). Nothing else.

### 6.2 Rate limiter state machine

Header format (per response; Kalandra's hand-written sample matches GGG's docs):

```
X-Rate-Limit-Policy: trade-search-request-limit
X-Rate-Limit-Rules: Account,Ip
X-Rate-Limit-Ip: 8:10:60,15:60:300,60:300:1800          # max hits : window s : penalty s
X-Rate-Limit-Ip-State: 1:10:0,1:60:0,1:300:0            # hits     : window s : restricted for s
Retry-After: 1800                                       # on 429
```

State, per policy:

```rust
struct Policy {
    rules: Vec<Rule>,                    // from the last readable headers
    restricted_until: Option<SystemTime>,// max(now + Retry-After, now + state restriction)
    in_flight: u32,                      // requests sent, response not yet read
}
struct Rule { name: String, max: u32, window: Duration /* + 2 s margin */, penalty: Duration,
              hits: VecDeque<SystemTime> /* send times, pruned at now - window */ }
struct Limiter { policies: HashMap<String, Policy>, endpoint_policy: HashMap<Endpoint, String> }
```

Algorithm:

1. **Acquire** (before sending, for endpoint E):
   - policy unknown for E (no response yet): allowed only if no other request for E is in flight (Q12: one at a
     time until headers arrive). Otherwise wait for that response.
   - `restricted_until > now` → not before then.
   - every rule: if `hits_in_window >= max`, the earliest time is `oldest_hit + window`. Take the latest of all.
   - if the earliest time is later than now + 1.5 s and the caller asked "no queue" (a search): return
     `RateLimited { until }`. Else sleep until then, re-check, then record `now` in every rule's `hits` and
     `in_flight += 1`.
2. **Update** (after every response, success or error, for its policy P from `X-Rate-Limit-Policy`):
   - map E → P.
   - parse rules strictly (TS8). Unreadable rule: skip, warn once per rule name, and keep the old rules.
   - per readable rule entry (keyed by rule name + window): new → create with `state_hits` hits at `now`
     (EE2/Kalandra add server hits as "now", conservative); existing → if server hits > local hits in window, add the
     difference at `now`; `max` and `penalty` updated in place.
   - all rules readable → remove local rules the server no longer lists.
   - state restriction > 0 or `Retry-After` present (429) → `restricted_until = max(existing, now + seconds)`.
   - `in_flight -= 1`.
3. **No retry**: a 429 is returned as `TradeError::RateLimited { until }`; the caller decides (the UI counts down).
4. **Persist** (`$XDG_STATE_HOME/oriath-gold/rate-limits.json`, written atomically after each update, at most once
   per second): per policy the rules (name, max, window, penalty), hit times within their windows, `restricted_until`;
   the endpoint → policy map. On load: drop hits older than their window and restrictions in the past; a file that
   does not parse, or has absurd values (window > 1 day, > 1000 hits per rule), is ignored with a warning (the file is
   untrusted input). Wall-clock times (`SystemTime`), since `Instant` does not survive a restart; a clock jump
   backwards only makes the limiter more cautious.
5. **Clock** injected (`trait Clock { fn now(&self) -> SystemTime }` + sleeping via tokio's paused time in tests), so
   the state machine is tested without waiting and without a network.
6. **Snapshot** for the UI: per policy, rules with hits/max/window, `restricted_until`, waiters.

Exit check "a burst of checks never draws a penalty": a test replays a burst of N checks against a fake server that
enforces the recorded rules and asserts no 429.

### 6.3 Search orchestration

```
check(item, filters, stats):
  kind = exchange if no stat enabled and item has a trade tag (TP3), else search
  search:
    body = build_search(filters, stats, item, refs)?          // QueryError
    res  = client.search(league, &body, no_queue)?            // RateLimited | Site | …
    pages = res.result chunks of 10 (ids validated)
    fetch pages 0 and 1 concurrently (both through the limiter), append in order
    while rows(grouped) < 10 or rows listed ≤ 2 times < 7, and fetched < min(result.len, 100):
        fetch next page (stop early if it would wait > 1.5 s: return partial with a flag)
    return SearchOutcome { query_id, total, inexact, listings, grouped }
  exchange:
    have = ["exalted","chaos"] for Divine Orb, ["divine","chaos"] for Exalted, ["divine","exalted"] for Chaos,
           else ["divine","exalted","chaos"]
    res = client.exchange(league, &build_exchange(filters, item, have))?
    keep listings with exactly one offer and item amount > 0; split by offer currency; sort by amount/items;
    first 8 per currency; per-currency totals as EE2 (`pathofexile-bulk.ts:195-226`)
```

- Grouping (EE2 `trade-api.ts:23-49`): a listing joins an existing row when same account and same price
  (currency + amount), or same account and that row is one of the last two; stackable rows add stack size, others
  count `listed_times`.
- Cancellation: one task per check; a new check or a hide aborts it (TD7).
- All of this lives in `og-core` behind a `Transport` trait (`async fn send(Request) -> Result<Response, TransportError>`
  with status, headers, body bytes). `reqwest` implements it (in `og-core` or `oriath-gold`; decision 12); tests
  implement it with recorded fixtures. No test reaches the network.

### 6.4 Error kinds

```rust
#[derive(thiserror::Error)]
pub enum QueryError {
    UnknownCategory(ItemCategory),
    MagebloodTooManyLegacies { duplicates: u32, checked: u32 },
    MagebloodFilterOnOtherItem,
    NotFinite { filter: &'static str },
}
#[derive(thiserror::Error)]
pub enum TradeError {
    Query(#[from] QueryError),
    RateLimited { until: SystemTime },          // our limiter refused, or a 429 with Retry-After
    Site { status: u16, code: u32, message: String },   // {"error":…}; e.g. "Query is too complex."
    NotJson { status: u16 },                    // HTML: maintenance, Cloudflare check
    UnexpectedStatus { status: u16 },           // non-2xx without an error body, 3xx
    BadResponse(serde_json::Error),             // JSON of the wrong shape
    TooLarge,                                   // body over the cap
    Transport(String),                          // connect, TLS, timeout (no URL with secrets: there are none)
    LeagueNotListed(String),                    // warning-level, from the leagues check
}
```

- Logging (`tracing`): request method + path + status + policy state at `debug`; never bodies of fetch/exchange at
  `info`; never `hideout_token`; no headers dumped (TS11).

### 6.5 Dependencies this unit adds

`tokio` (worker runtime, `time`, `sync`), `reqwest` (`rustls-tls`, `json`, no default features), `url`. Persisted
state reuses `serde_json`. No date crate unless the estimator's age weighting needs one (M3).
