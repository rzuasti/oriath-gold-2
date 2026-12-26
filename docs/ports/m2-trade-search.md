# M2 port: filters, query building and trade client

Review before and design ([porting process](../plan.md#porting-process), steps 2–4) for M2. No Rust code yet.

## 1. Header

- Unit: M2 — price-check filters, query building, trade client, rate limiter, bulk exchange, leagues, trade data.
- Upstream: Exiled Exchange 2 `a025aebe` (MIT); Kalandra `32381f70` (AGPL-3.0), only the rows
  [port-scope](../port-scope.md) lists (decisions 5, 26).
- Scope: [port-scope](../port-scope.md), tables "Price-check filters (EE2)", "Query building and trade client
  (EE2)", "Kalandra", and the owner answers.
- Date: 2026-12-27.
- Full findings, file by file, with `file:line` and verdicts, are in three appendices; this document summarises them
  and decides the design:
  - [review-filters](m2/review-filters.md): item and stat filters, presets, Mageblood, helpers, calc-q20 (IDs `F…`,
    questions `Q-F…`).
  - [review-pseudo-kalandra](m2/review-pseudo-kalandra.md): pseudo stats, item and waystone properties,
    anointments, missing-fractured rule, Kalandra's value filters, mismatched damage, waystone bonuses, base
    resistance (IDs `P…`, `K…`, questions `Q1`–`Q7`).
  - [review-query-client](m2/review-query-client.md): query building, search and fetch, bulk exchange, rate
    limiter, leagues, trade data download (IDs `Q…`, `T…`, questions `QQ…`).

Upstream read: about 7,400 lines of EE2 (`price-check/filters/`, `price-check/trade/`, `calc-q20.ts`,
`Leagues.ts`, `TradeData.ts`, the Electron proxy) and about 1,400 of Kalandra (value filters and their hooks, tests).

## 2. Review before: summary

### Security

- **The rate limiter breaks the project rules** (TS9, TD2, TD5, TS8): EE2 ignores `Retry-After`, the restriction
  seconds in `-State` and the penalty; keys limiters by endpoint, not by `X-Rate-Limit-Policy`; seeds each with a
  guessed 1 request per 5 s; a malformed header becomes `NaN` and stalls or throws; leagues and trade-data downloads
  skip the limiter (TS10). Verdict: own design (§7), not a port.
- **Untrusted input reaches URLs unencoded** (TS1, TS2): the league in the path, listing ids from the search response
  in the fetch path. Verdict: `url::Url` path segments; ids accepted only if `[0-9A-Za-z]{1,128}`.
- **Responses are cast, not checked** (TS3, TS13): HTML answers (Cloudflare, maintenance) give a generic error;
  non-2xx JSON is treated as data; bulk divides by a possibly zero amount. No timeouts, no size caps, redirects
  followed (TS4, TS7). Verdict: typed serde structs, error enum, timeouts, body caps, no redirects.
- **Secrets and personal data** (TS5, TS11, TS12): the Electron proxy sends session cookies (a `POESESSID` from the
  built-in browser), a leagues error dumps every response header into the UI, the fetch fixture keeps real account
  names and `hideout_token`. Verdict: no cookies, no sign-in, only `Accept`/`Content-Type`/`User-Agent` sent; listings
  never logged above `debug`; recorded fixtures scrubbed.
- **Crashes on odd items or data** (FS1–FS4, PS1–PS2, QS3–QS4, PS8): `!` assertions on lookups and rolls, a
  missing pseudo stat crashes the check, `tradeId` may be `undefined`. Verdict: `Option` everywhere; a missing value
  drops one filter (logged at debug); every hard-coded ref checked by a data test.
- **Bad numbers reach the query** (FS5, FS6, PS3, QS2): division by zero, negative counts (Mageblood duplicates,
  empty modifiers), `NaN` comparisons that enable eDPS by accident. Verdict: explicit guards and clamps;
  `serde_json` refuses non-finite floats, so the builder returns `QueryError` instead of sending `null`.

### Efficiency

- Small n everywhere (tens of stats); no hot loops. Changes: stat refs resolved once at load (QE1, PS1), static rule
  tables (PE1), no deep copies (FE2), no simulation per search in the limiter (TE2), grouping built incrementally
  (TE3), trade data cached on disk instead of re-downloaded every 2 h (TE5), no tooltip work per listing (TE4).

### Design and separation of concerns

- Options come from Vue and `AppConfig`; trade options are copied into every preset (FD1, FD2). Verdict: a plain
  `FilterOptions` (filters) and `TradeOptions` (query), filled by the app from the config.
- Internal property filters (`item.armour`, `item.total_dps`, …) travel as fake trade ids, found by position
  (`INTERNAL_TRADE_IDS[12+value]`) and string compare (FD3, FS7, QD2, PD4). Verdict: an `InternalId` enum.
- Hide reasons are i18n keys that also drive logic, with a `"dont_hide_me"` sentinel and two unprefixed keys (FD5,
  PD1). Verdict: `HideReason` enum; the UI words it.
- Steps consume stats from a mutable context in a fixed order (FD7, PD5). Verdict: keep the semantics, make the
  context explicit.
- Property filters build fake stats, modifiers and sources to reuse the stat-filter code (PD2). Verdict: a direct
  constructor over a shared roll module (FD9).
- The query builder mutates its input (QD1); `requestResults` mixes transport, cache, currency conversion, display
  names and tooltips (QD4). Verdict: a pure builder; the client returns raw typed listings; conversion is M3's, display
  M4's.
- Item editor, Vue state, Electron proxy, realm and language hosts, sign-in (FD6, TD1, QD5, TS5). Verdict: drop.

### Simplicity

- PoE 1 kinds and fields throughout (FP1–FP4, QP1, PD6, PD7). Verdict: drop.
- Dead code: `goodness`/`enableGoodRolledFilters`, `OTHER_PSEUDO_STATS`, `calcPropPercentile`, the `count`/`max`
  modes of `statSourcesTotal`, `refEffectsPseudos`, `metaNotFilter`, `replaces`, `isSingleAttrArmour` (always true),
  `percent-merge`/`flag-merge`, 163 lines of commented pseudo rules (FP5, PP1–PP4, PS7). Verdict: drop.
- **Unreachable upstream branches**: the uncut-gem filters (uncut gems parse as Currency, FP6), the logbook per-area
  preset (FP7), the waystone category `Waystone` (QP1), and Kalandra's waystone bonus switch in EE2's flow (PC4).
- Options nobody sets here (owner Q8 fixes them): `defaultAllSelected`, `activateStockFilter`, previous-item currency,
  `useEn`, `apiLatencySeconds`, `listed` (FP8, PD9, TD4, QP8).
- Repeated blocks become tables: 12 equipment property cases, 9 waystone cases (QP6–QP7, PE5).
- `dp` is `true` or `2` in the data; `2` (crit) is smuggled through a boolean upstream and matters for rounding and
  ranges (FC3, PD3). Verdict: an enum in the data model (Q-F3).

### Scope

- Everything above is settled by [port-scope](../port-scope.md) except the open questions in §10.
- Bugs not carried over: Mageblood Legacy stats added twice to the query (QS5); waystone properties sent without
  `max` (QP6, "FIXME" upstream); limiter stalls (TS8); stale search errors overwriting newer ones (TD7).
- Upstream tests: about 150 cases in scope (§9). Nobody upstream tests presets, the query builder beyond 12 Kalandra
  cases, bulk exchange, the rate limiter or leagues; those get our own tests from recorded responses.

## 3. Changes to M1 code

| Change | Where | Why |
| --- | --- | --- |
| `BaseType::trade_tag: Option<String>` (640 records) | `data/items.rs` | Exchange `want`; search kind; stack-size filter |
| `UniqueBase::fixed_stats: Vec<String>` (25 records) | `data/items.rs` | Variant tag on unique filters |
| `Stat::better: Better` (`Positive`, `Negative`, `Neutral`; data 1/−1/0) | `data/stats.rs` | Which side of a range to search |
| `StatTrade::option: bool`, `inverted: bool` | `data/stats.rs` | `id|option` stats; trade-inverted rolls |
| `StatMatcher::oils: Option<String>` | `data/stats.rs` | Anointments |
| `Stat::dp: Decimals` (`None`, `Auto`, `Places(u8)`) instead of `bool` (Q-F3) | `data/stats.rs`, `parser/stats.rs` | Crit's two decimals change rounding and the default range |
| `Item::source_stat(&StatSource)`, `Item::source_modifier(&StatSource)` | `item.rs` | Sources are indexes |
| `Item::max_rune_sockets()` (from `parser::runes::max_sockets`) | `item.rs` | Uniques gate before pseudo filters |
| `stat_sources_total`, `translate_stat_with_roll` (sum mode only) | `item.rs` | Moved from M1 to here (plan) |
| `GameData::pseudo_stat(ref)`, `find_and_resolve_by_ref(ref, mod_type, category)` | `data.rs`, `parser/stats.rs` | Pseudo totals; cannon rule. Resolver shared with the parser |
| `ItemCategory::trade_id()` | `item.rs` or `trade/query.rs` | Relaxed search; replaces `CATEGORY_TO_TRADE_ID` |

The `GameData` stat-by-ref index (kept in M1 for this) gets its consumers.

## 4. Modules

| Module | Holds | From |
| --- | --- | --- |
| `filters` (mod.rs) | `presets(item, data, opts) -> Presets`, `FilterOptions` | `create-presets.ts` |
| `filters::model` | `ItemFilters`, `StatFilter`, `Numeric`, `Toggle`, flag enums, `InternalId`, `FilterTag`, `HideReason`, `Presets` | `interfaces.ts` |
| `filters::roll` | Rounding, decimals, percent ranges, `better`, negate | `util.ts`, roll parts of `create-stat-filters.ts` |
| `filters::q20` | `QUALITY_STATS`, `prop_at_20_quality`, `calc_prop_bounds`, `calc_flat`, `calc_increased` | `calc-q20.ts` |
| `filters::item` | Item filters, dispatched by kind (gem, trial, stackable, waystone, logbook, unique, equipment) | `create-item-filters.ts`, `common.ts` |
| `filters::stats` | Stat to filter, exact and default stat filters, final tweaks, max modifiers by slot, empty modifier | `create-stat-filters.ts` |
| `filters::pseudo` | Pseudo totals (resistances, attributes, life, mana, ES, movement speed, tablet uses) | `pseudo/index.ts` |
| `filters::properties` | Defences and weapon properties at q20, elemental choice | `pseudo/item-property.ts` |
| `filters::waystones` | Waystone properties, 8-modifier filter, bonus switch | `pseudo/maps.ts`; Kalandra `waystone-modifiers.ts` |
| `filters::anointments` | Oils decode, high-value rule | `pseudo/anointments.ts` |
| `filters::fractured` | Missing-fractured rule | `pseudo/missing-fractured-rules.ts` |
| `filters::mageblood` | Mageblood preset | `create-unique-filters.ts` |
| `filters::value` | Smart defaults: valuable stats, jewel stats, mismatched damage, magic crafting base | Kalandra `value-filters.ts`, `jewel-stats.ts`, `mismatched-damage.ts` |
| `filters::base_resistance` | Total resistance of a magic base | Kalandra `base-item-resistance.ts` |
| `trade::api` | Request and response types, `Listing`, `Offer`, error bodies | `pathofexile-trade.ts`, `pathofexile-bulk.ts` (types) |
| `trade::query` | `build_search`, `build_exchange`, `QueryRefs` (refs resolved once), category trade ids | `pathofexile-trade.ts` (`createTradeRequest`, Mageblood), `pathofexile-bulk.ts` |
| `trade::limiter` | Rate limiter state machine, header parser, persisted state | own (§7); EE2 `RateLimiter.ts`, `common.ts` as reference |
| `trade::transport` | `Transport` trait; `HttpTransport` over reqwest | own; EE2 `main/src/proxy.ts` as reference |
| `trade::client` | Search, fetch, exchange, leagues, data lists; every request through the limiter | `pathofexile-trade.ts`, `pathofexile-bulk.ts`, `Leagues.ts`, `TradeData.ts` |
| `trade::check` | One price check: search kind, paging, grouping, bulk split | `trade-api.ts`, `bulk-api.ts`, `common.ts` |

- Provenance headers: EE2 files `@ a025aebe (MIT)`; Kalandra files `@ 32381f70 (AGPL-3.0)`; where we adopt a
  Kalandra fix inside EE2 code, cite both.
- `og-core` stays headless: the trade client does network I/O through `Transport` (reqwest, decision 12) but no file
  I/O. The app owns files (config, trade-data cache, limiter state) and passes values in.
- New dependencies, added with the code that needs them: `tokio` (`time`, `sync`, `rt`), `reqwest` (`rustls-tls`,
  `json`, no default features), `url`; `toml` in the app for the config (§8).

## 5. Filter model

```rust
pub struct Presets { pub active: PresetKind, pub presets: Vec<Preset> }
pub enum PresetKind { Default, BaseItem, Exact, Mageblood }
pub struct Preset { pub kind: PresetKind, pub item: ItemFilters, pub stats: Vec<StatFilter> }

pub struct FilterOptions { pub stat_range: u32, pub smart_defaults: bool }   // config keys (owner Q8)

pub struct ItemFilters {
    pub search: Search,                          // name and base type, ref names only (FD12)
    pub relaxed: Option<Toggle<ItemCategory>>,   // category search instead of the base (FP10: none for cannons)
    pub rarity: Option<Toggle<RarityFilter>>,    // Normal | Magic | NonUnique
    pub item_level: Option<Numeric>,
    pub requires_level: Option<Numeric>,
    pub quality: Option<Numeric>,
    pub rune_sockets: Option<Numeric>,
    pub gem_level: Option<Numeric>,
    pub waystone_tier: Option<Numeric>,
    pub area_level: Option<Numeric>,
    pub ascendancy_points: Option<Numeric>,
    pub ultimatum_hint: Option<Toggle<UltimatumHint>>,
    pub stack_size: Option<Numeric>,
    pub unidentified: Option<Toggle<Option<u32>>>,   // with tier when the item has one
    pub unrevealed: Option<Numeric>,             // count of unrevealed modifiers (EE2 `veiled`)
    pub corrupted: Corruption,                   // Any | No | Yes { twice: Option<bool> }
    pub mirrored: Flag, pub sanctified: Flag, pub fractured: Flag, pub foil: Flag,   // Any | No | Yes (FP16)
}
pub struct Numeric { pub value: u32, pub max: Option<u32>, pub enabled: bool }
pub struct Toggle<T> { pub value: T, pub enabled: bool }

pub struct StatFilter {
    pub search: StatSearch,                      // what the query reads
    pub view: StatView,                          // what the panel and the rules read
}
pub struct StatSearch {
    pub target: Target,                          // Stat { ids: Vec<String> } | Internal(InternalId); no ids = not searchable
    pub option: Option<f64>,                     // `id|option`
    pub min: Option<f64>, pub max: Option<f64>,
    pub invert: bool,                            // trade-inverted rolls
    pub not: bool,
    pub enabled: bool,
    pub extra: Option<Extra>,                    // Elemental choice and rolls | EmptyModifier counts | Legacy values
}
pub struct StatView {
    pub stat_ref: String, pub text: String, pub tag: FilterTag, pub hidden: Option<HideReason>,
    pub roll: Option<FilterRoll>,                // value, default range, bounds, decimals, negated
    pub sources: Vec<StatSource>,                // indexes into the item's modifiers
    pub oils: Option<[Emotion; 3]>,
}
```

- `InternalId`: `Armour`, `Evasion`, `EnergyShield`, `Ward`, `Block`, `TotalDps`, `PhysicalDps`, `ElementalDps`,
  `Crit`, `Aps`, `ReloadTime`, `Spirit`, `EmptyModifier`, `MagicRarity`, `WaystoneRevives`, `WaystonePackSize`,
  `WaystoneMagicMonsters`, `WaystoneRareMonsters`, `WaystoneDropChance`, `WaystoneItemRarity`,
  `MagebloodDuplicates`. No gold, no base percentile.
- `FilterTag` covers every `ModifierType` (FD4: `Veiled` and `Sanctum` included) plus `Property`, `Pseudo`,
  `Variant`, `Mutated`, `CorruptedEnchant`.
- Building filters is infallible: missing data drops one filter with `tracing::debug!`.
- `og-ui` will edit `enabled`, `min`, `max`, `option` and the preset choice; nothing in the model is UI state beyond
  that.

### Pipeline (order kept from upstream; steps consume stats explicitly)

1. Item filters by kind (a `match` instead of EE2's early-return chain).
2. Exact preset: waystone properties (+ bonus switch when smart defaults are on, Q1); tablet pseudo; one filter per
   remaining stat; exact rules (tier ≤ 2 explicits on, desecrated and crafted off, fractured items, `# uses
   remaining` pinned); missing-fractured rule; empty modifier; category rules.
3. Default preset: item properties (consume their stats) → pseudo totals (consume their sources) → one filter per
   remaining stat (fractured/desecrated/crafted searched as explicit when an explicit id exists) → unrevealed items
   off → final tweaks (flask enchants, runes on uniques, empty modifier, anointments, twins hidden, skill gem,
   waystones, tablets, low-ilvl `Rarity: Magic`, uniques with ≤ 3 visible filters on) → value filters (smart
   defaults).
4. Presets per kind: exact-only kinds (unidentified, normal, no craftable record, flask, relic, waystone, tablet,
   wombgift, assassin coin, trials); Mageblood; default plus base-item preset (with `total_resistance_of_base`, Q6)
   when the item has crafting value and is not likely finished.

## 6. Query building

- `build_search(item, &ItemFilters, &[StatFilter], &TradeOptions, &QueryRefs) -> Result<SearchRequest, QueryError>`:
  pure, no mutation (QD1). `build_exchange(item, &ItemFilters, &TradeOptions, have) -> ExchangeRequest`.
- Typed request structs (review-query-client §6.1); `Option` fields skipped; field order fixed so recorded bodies
  compare byte for byte.
- One table `InternalId → (filter group, key, side)` for properties (QP6–QP7); waystone properties send min and max
  (QQ1).
- Stat groups in EE2's order: `and` first, then empty-modifier count, flask not, elemental not, Mageblood count, not
  group, ring count, multi-id counts. Mageblood Legacy stats consumed once (QS5).
- `QueryRefs` resolves at load the stats the builder names (empty-modifier pseudo ids, `#% increased effect`, added
  fire/cold/lightning damage, `Legacy of #`); a missing ref fails a data test, not a price check.
- `TradeOptions { league, collapse: bool }`; listing type fixed: `securable` for search, `online` for exchange (QQ13).
- Category ids from `ItemCategory::trade_id()`, an exhaustive `match`; a test lists every category and its id or
  none. Waystones send `map.waystone` if a hand check confirms it (QQ5).

## 7. Trade client and rate limiter

### Transport and requests

```rust
trait Transport: Send + Sync {
    fn send(&self, req: Request) -> impl Future<Output = Result<Response, TransportError>> + Send;
}
struct Request { method, url: Url, body: Option<Vec<u8>> }
struct Response { status: u16, headers: Vec<(String, String)>, body: Vec<u8> }
```

- `HttpTransport` (reqwest, rustls): connect timeout 5 s, total 15 s, no redirects, body cap 4 MiB (8 MiB for
  `data/stats`), headers sent: `Accept`, `Content-Type` (POST), `User-Agent: oriath-gold/<version>
  (+https://github.com/rzuasti/oriath-gold-2)`. No cookie jar (QQ12).
- Tests use a `ReplayTransport` over recorded fixtures. No test reaches the network.
- Endpoints: `POST /api/trade2/search/{league}`, `GET /api/trade2/fetch/{ids}?query={id}`,
  `POST /api/trade2/exchange/{league}`, `GET /api/trade2/data/leagues`, `GET /api/trade2/data/{items,stats}`.
  League as a percent-encoded path segment; ids validated (TS1, TS2).
- Responses: `{error}` body → `TradeError::Site`; non-JSON → `NotJson { status }`; non-2xx without an error body →
  `UnexpectedStatus`; wrong shape → `BadResponse`; `null` fetch entries (gone listings) dropped.
- `Listing` keeps what M3 and M4 need: id, price (amount, currency trade tag), indexed time, account name, online
  status, instant buyout, stack size, item level, corrupted. No tooltip (deferred), no currency conversion (M3).

### Rate limiter (own design, CLAUDE.md rules and owner Q12)

- State per **policy** (`X-Rate-Limit-Policy`), not per endpoint; each endpoint maps to the policy its last response
  named. Per rule (`Ip`, `Account`, …, keyed by name and window): max hits, window (+ 2 s margin), penalty, send
  times within the window. Per policy: `restricted_until`, requests in flight.
- **Acquire** before each request: endpoint with no known policy → one request in flight at a time until headers
  arrive (Q12); restricted → not before `restricted_until`; each rule full → not before its oldest hit + window. A
  search that would wait ≥ 1.5 s is refused with `RateLimited { until }` (EE2's threshold, QQ4); fetch pages wait,
  but the check stops fetching more pages once one would wait > 1.5 s and returns what it has.
- **Update** after every response, errors and 429s included: strict header parser (TS8; an unreadable rule is
  skipped and logged once, and then no known rule is removed); server hit counts raise local counts (as now);
  `-State` restriction or `Retry-After` set `restricted_until = max(existing, now + seconds)`.
- **No retry**: a 429 returns `RateLimited { until }`; the caller decides (the panel counts down, M4).
- **Persistence**: `Limiter::state() -> LimiterState` and `Limiter::restore(LimiterState)` (serde, wall-clock
  times); the app writes `$XDG_STATE_HOME/oriath-gold/rate-limits.json` atomically after updates (at most once per
  second) and loads it at start. The file is untrusted: unreadable or absurd values (window > 1 day, > 1000 hits) →
  ignored with a warning; old hits and past restrictions dropped.
- **Clock** injected; tests run on tokio's paused time. Exit check "a burst never draws a penalty": a fake server
  that enforces recorded rules, a burst of checks, no 429.
- `snapshot()` for the panel: per policy, hits/max per rule, `restricted_until`, waiters.

### One price check (`trade::check`)

- Search kind: no enabled stat filter and the item has a trade tag → exchange; else search (TP3).
- Search: build → search (refused if it would wait) → fetch the first two pages of 10 at once → more pages one at a
  time while fewer than 10 grouped rows or fewer than 7 rows listed at most twice, up to 100 ids (QQ11).
- Grouping as EE2: same account and same price, or same account among the last two rows; stackables add stack
  sizes, others count listings. Always grouped locally; `collapse` is sent when the config key is on (QQ8).
- Exchange: `have` = divine/exalted/chaos minus the item itself; offers with exactly one entry and a non-zero amount;
  split by currency; first 8 per currency.
- One task per check; a new check or a hide aborts it (TD7). Aborted requests still count in the limiter.

### Errors

```rust
pub enum QueryError { UnknownCategory(ItemCategory), MagebloodTooManyLegacies { .. }, NotFinite { filter: &'static str } }
pub enum TradeError {
    Query(QueryError), RateLimited { until: SystemTime }, Site { status: u16, code: u32, message: String },
    NotJson { status: u16 }, UnexpectedStatus { status: u16 }, BadResponse(serde_json::Error), TooLarge,
    Transport(String), LeagueNotListed(String),
}
```

## 8. The app (`oriath-gold`)

- **Config file** `$XDG_CONFIG_HOME/oriath-gold/config.toml`: `league`, `smart_defaults` (default on),
  `stat_range` (default 10), `collapse_by_account` (default on). M4 adds the rest (hotkeys, window class, GPU, price
  service URL). Unknown keys are an error.
- **Trade data cache** `$XDG_CACHE_HOME/oriath-gold/trade-{items,stats}.json`: loaded at start; downloaded through
  the limiter when older than 24 h; kept if a download fails or a list shrinks (QQ10).
- **Leagues**: fetched once per daemon start; a configured league not in the list is kept, logged and reported
  (QQ9); private leagues (`(PL…)`) are never flagged.
- **`oriath-gold check [file] --json`**: item text in; prints the parsed item summary, the active preset's filters,
  the request body, and the outcome (listings or offers, total, partial flag) or the error. Runs against the live
  site, by hand, one at a time.
- **`oriath-gold check --record <dir>`**: also writes each request and response (status, rate-limit headers, body)
  as a fixture, scrubbed: account and character names replaced (`Seller01#0001`), `whisper`, `whisper_token`,
  `hideout_token` and stash names removed. Recorded fixtures go to `crates/core/tests/fixtures/trade/recorded/`.

## 9. Tests

| Source | Cases | Notes |
| --- | --- | --- |
| EE2 `create-item-filters.test.ts` | 42 | Unidentified, enabled-by-default, ascendancy points both ways |
| EE2 `create-stat-filters.test.ts` | 23 | Max modifiers by slot |
| EE2 `skillGem.test.ts` (filter cases) | 3 | Renamed to what they check: uncut gems search by base, no gem level (Q-F1) |
| EE2 `pseudo/index.test.ts` | 7 | The 4 `filterPseudoSources` cases test a private helper through mocks: not ported |
| EE2 `pseudo/item-property.test.ts` | 4 | `FishingRod` (PoE 1) replaced by a PoE 2 weapon |
| EE2 `missing-fracture-rules.test.ts` | 4 | Three assert nothing upstream (PP11): ported with real assertions |
| EE2 `pathofexile-trade.test.ts` (unrevealed count) | 2 | |
| EE2 `useTradeApi.test.ts` | 7 | Paging and error propagation, over `ReplayTransport` |
| Kalandra `value-filters.test.ts` | 34 | 11 Kalandra-only fixtures; divergent expectations decided per case (Q2) |
| Kalandra `base-item-resistance.test.ts` | 5 | |
| Kalandra `waystone-modifiers.test.ts` | 2 | Retargeted to EE2's 8-modifier filter |
| Kalandra `anointments.test.ts` | 4 | The 2 cases on Kalandra's oil format dropped |
| Kalandra `property-filters.test.ts` | 12 | Without `map_gold`; Kalandra's two waystone texts added as fixtures (QQ1) |
| Kalandra `pathofexile-trade.test.ts` (fetch decoding) | 1 | Gone listings dropped, a broken listing kept |
| **Total** | **150** | |

Own tests:

- Presets per kind, the exact and default stat filters, final tweaks, stat-to-filter (text, tags, ranges, negate),
  Mageblood, rounding, q20, the clamps (FS6), from EE2's fixtures and the 8 game items.
- Data tests: every hard-coded ref (filters, pseudo, properties, value filters, jewel stats, query refs) exists with
  the trade-id type it is used with; every `oils` decodes; the 13 emotions are items; every category has a trade id
  or a deliberate none.
- Query builder: one recorded request per MVP kind compared byte for byte.
- Limiter: header parser (good, malformed, missing), acquire/update on paused time, `Retry-After`, restrictions,
  persistence round trip and untrusted files, the burst test.
- Client: replayed search, fetch, exchange, leagues, 429, HTML answer, `{error}` answer, oversize body.

## 10. Open questions

| # | Question | Proposal |
| --- | --- | --- |
| 1 | Q-F3: `dp` is `true` or `2` in the data; `2` (crit) changes rounding and ranges. Change `Stat::dp` to an enum (touches M1 code)? | Yes |
| 2 | Q-F1, Q-F2: drop the unreachable uncut-gem filters and the dead logbook preset (keep parsing logbook areas)? | Yes |
| 3 | Q-F4, Q7: drop the options Q8 fixed (`defaultAllSelected`, `activateStockFilter`, previous currency, `useEn`, `apiLatencySeconds`, `listed`)? | Yes |
| 4 | Q1: Kalandra's waystone bonus switch never runs in EE2's flow. Hook it into EE2's exact waystone preset (smart defaults on, rare, not unrevealed) instead of porting Kalandra's waystone flow? | Yes |
| 5 | Q5: EE2's reload-time range ignores `#% increased Reload speed`; Kalandra fixed it (not in the listed scope, 2 tests). Port the fix? | Yes |
| 6 | Q3: add the Vaal Beacons tablet line EE2 misses (Kalandra adds it, with a data-driven test)? | Yes |
| 7 | Q2: some Kalandra value-filter expectations may rest on Kalandra edits outside scope. Port the tests and ask per diverging case? | Yes |
| 8 | QQ1: Kalandra's property-filter tests expect waystone properties with `max` and its own waystone texts. Adopt (fixes EE2's FIXME), drop `map_gold`? | Yes |
| 9 | QQ6: Kalandra's other trade specs (limiter, responses, leagues, bulk, Mageblood query) are outside decision 26. Use their case names as a checklist only, and port `mageblood.test.ts` with the Mageblood unit? | Checklist only; ask before porting `mageblood.test.ts` |
| 10 | QQ7: EE2 searches at once only for some kinds; rares wait for a click. Search at once for every kind (the estimate needs listings)? | Yes; record as a decision; M4 may revisit |
| 11 | QQ4: refuse a search that would wait ≥ 1.5 s (shown as a countdown) instead of queueing it? | Yes |
| 12 | QQ3, QQ5: `twice_corrupted` and `map.waystone` — keep only if a hand check against the site confirms them? | Yes |
| 13 | Q4, Q6, Q-F5, Q-F6, Q-F7, QQ8–QQ13: parity choices (missing-fractured ids, ungated base resistance, flask enchant rule, exact-only kinds, low-ilvl magic filter owner, collapse key, league not listed, trade-data refresh, paging, no cookie jar, fixed listing type) | As proposed in the appendices |
| 14 | Config file now (§8) instead of CLI flags, with the four M2 keys; M4 extends it? | Yes |

## 11. Order of work

Per the plan, kind by kind, each end to end before the next:

1. Foundation: data and model changes (§3), `trade::api`, `Transport`, limiter, client (leagues and data lists
   first), config file, trade-data cache, `check --record`. Record by hand: leagues, data lists, one search, one fetch
   page, one exchange, a 429 if one happens on its own (never provoked).
2. Rares and magic items: filter model, roll, q20, item filters (equipment), stat filters, pseudo, properties,
   anointments, fractured rule, presets (default, base item, exact), value filters, mismatched damage, base
   resistance, query, search and fetch, `check --json`.
3. Uniques, with Mageblood.
4. Currency and stackables: exchange.
5. Gems, waystones (properties, 8-modifier filter, bonus switch), tablets, trials, logbooks.

Each kind ends with its review after and a live check by hand of one real item.
