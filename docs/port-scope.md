# Port scope

Port scope (phase PS), with the owner's answers to the open questions applied.

- Pinned: EE2 `a025aebee21c7cda8076186806df482bba791204` (MIT), Kalandra `32381f70069ef7021dad83526360d75bbadbcad9`
  (AGPL).
- MVP scope (decision 7): rares and magic items, uniques, currency and stackables, gems, waystones, tablets.
- Also: English only; no sign-in; no settings UI (config file instead).
- Paths: EE2 paths are under `renderer/` unless they start with `public/`; Kalandra paths are relative to its repo root.
- Lines: `wc -l`, split by function where a file holds several units, so they are approximate (±10%).
- Not inventoried: Vue components, other widgets (map check, stash search, client log, …), Electron main process.

## Game data (EE2)

| Unit | Upstream path(s) | Lines (approx) | Tests/fixtures | Depends on | Purpose (one line) | Flags | Proposal | Reason |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Data record types | `src/assets/data/interfaces.ts` (1–150) | 150 | — | — | Shapes of `BaseType`, `Stat`, `StatGroup`, matchers, resolvers | none | port | Every lookup and the parser use them |
| Client strings | `src/assets/data/interfaces.ts` (`TranslationDict`, 151–313), `src/assets/client-string-loader.ts`; data `public/data/en/client_strings.js` (183) | 174 | via parser tests | data file | Game UI strings and regexes the parser matches on | other languages; PoE1 keys (influences, heist, blight, metamorph, eldritch, sentinel, incursion) | port | English labels the parser needs, as constants in `og-core` (Q1); the `.js` file is not synced |
| Item table lookup | `src/assets/data/index.ts` (`loadItems`, binary search, ndjson iterators, globals) | 175 | `specs/Parser/*` | `items.ndjson` | Find bases, uniques, gems by name or ref name | none | port | Core of base detection; rebuilt as in-memory maps |
| Stat table lookup | `src/assets/data/index.ts` (`loadStats`, `pseudoStatByRef`, `resolveFirstStatRef`) | 101 | `specs/Parser/stat-translation.test.ts` | `stats.ndjson` | Find stats by match string or ref | none | port | Core of modifier matching |
| Stat ref validation | `src/assets/data/index.ts` (`stat()`, `DELAYED_STAT_VALIDATION`, `init`) | 45 | — | stat lookup | Checks that hard-coded stat refs exist in the data | none | port | As a test, not a startup check |
| Catalyst tables | `src/assets/data/index.ts` (`loadUltraLateItems`, catalyst part) | 40 | — | item lookup | Quality type of rings and amulets | none | port | Parser's quality parsing needs it |
| Augment (rune/soul core) tables | `src/assets/data/index.ts` (augment part, `augmentsToLookup*`, `groupAugments`), `interfaces.ts` (314–391) | 229 | `specs/data/dataLoader.test.ts` (59) | item lookup | Index runes and soul cores by trade id for rune identification | none | port | Rune identification is in the MVP (Q3) |
| Trade-site data fallback | `src/assets/data/index.ts` (`loadTradeData`), `src/web/background/TradeData.ts` | 312 | `specs/data/items.json`, `stats.json` (40.6k, trade API snapshots) | trade site | Recognise items and stats missing from the synced data | live dependency | port | In the MVP (Q2); tests replay the snapshots |
| Index file builder | `src/assets/make-index-files.mjs`, `src/assets/vite-plugin-make-indexes.ts` | 194 | — | — | Build `.bin` hash indexes at build time | Electron/Vue plumbing | drop | Rust builds its maps at load |
| Drop table, patrons | `src/assets/data/index.ts` (`ITEM_DROP`, `APP_PATRONS`), `public/data/item-drop.json`, `patrons.json` | 15 | — | — | Related-items widget, credits | Electron/Vue plumbing | drop | No such features |
| Language switching | `src/assets/data/index.ts` (`init`, `loadForLang` lang handling); `public/data/<9 languages>/` | 38 | — | config | Load data for the chosen language | other languages | drop | English only |

## Parser and item model (EE2)

| Unit | Upstream path(s) | Lines (approx) | Tests/fixtures | Depends on | Purpose (one line) | Flags | Proposal | Reason |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pipeline and sections | `src/parser/Parser.ts` (`parseClipboard`, `itemTextToSections`, parser list, glue) | 205 | `specs/Parser/parsers.test.ts` | all below | Split item text into sections; run section parsers once each | perf marks, `neverthrow` | port | Entry point |
| Language detector | `src/parser/Parser.ts` (`LANGUAGE_DETECTOR`) | 69 | — | config | Report "wrong language" for non-English text | other languages | drop | English only; a plain parse error is enough |
| Name plate and rarity | `src/parser/Parser.ts` (`parseNamePlate`, `markupConditionParser`, `isItemMissingItemClass`) | 113 | `parsers.test.ts`, `skillGem.test.ts` | client strings | Item class, rarity, name, base; meta gems without class line | reads `AppConfig` for error text | port | Every item kind |
| Name normalisation | `src/parser/Parser.ts` (`normalizeName` magic part, `parseSuperior`, `parseExceptional`), `src/parser/magic-name.ts` | 89 | `specs/Parser/magic-name.test.ts` (English cases) | item lookup | Strip affixes from magic names, "Superior"/"Exceptional" | `magic-name.ts` reads `AppConfig` for cmn-Hant | port | Magic items are in scope |
| Name normalisation, PoE 1 | `src/parser/Parser.ts` (`normalizeName` blight and metamorph parts, `parseRuneforged` no-op) | 53 | — | — | Blighted maps, metamorph organs | PoE1-only | drop | Not in PoE 2 |
| Base lookup and variants | `src/parser/Parser.ts` (`findInDatabase`, `pickCorrectVariant`) | 127 | `parsers.test.ts`, `integration.test.ts` | item lookup | Resolve base or unique record; pick variant by AR/EV/ES or mod | PoE1 branches (div cards, beasts, voidstone, map colour tiers); trade fallback | port | Without PoE 1 branches; fallback deferred with the trade data |
| Item model | `src/parser/ParsedItem.ts`, `src/parser/meta.ts` | 343 | `specs/Parser/items.ts` (1671) | data types | `ParsedItem`, rarity, categories, category sets | PoE1 fields and categories (influences, heist, sentinel, logbook, incursion, cluster jewel, …) | port | Trimmed to PoE 2 categories |
| Item flags | `src/parser/Parser.ts` (unidentified, corrupted, mirrored, sanctified, foil, fractured) | 70 | `sectionUnit.test.ts` (unid), `fractureParsers.test.ts` | client strings | Boolean and tier flags | none | port | Used by filters for all kinds |
| Item level, requirements, note | `src/parser/Parser.ts` (`parseItemLevel`, `parseRequirements`, `parsePriceNote`) | 54 | `parsers.test.ts` | client strings | Item level, level/attribute requirements, price note | coffin corpse level is PoE1 | port | Filters use item level and requirements |
| Gems | `src/parser/Parser.ts` (`parseGem`, `parseQualityNested`) | 60 | `skillGem.test.ts` | catalyst tables | Gem level, quality, catalyst quality type | none | port | Gems are in scope |
| Gems, PoE 1 | `src/parser/Parser.ts` (`parseSockets`, `parseVaalGemName`) | 58 | — | — | Gem socket links; Vaal gem names (disabled upstream) | PoE1-only; dead code | drop | Not in PoE 2 |
| Stack size | `src/parser/Parser.ts` (`parseStackSize`) | 26 | — | client strings | Stack size of currency and stackables | none | port | Currency and stackables |
| Armour, weapon, caster props | `src/parser/Parser.ts` (`parseArmour`, `parseWeapon`, `parseCaster`, `applyElementalAdded`) | 238 | `parsers.test.ts`, `integration.test.ts` | client strings | AR/EV/ES/block, damage, crit, APS, added elemental | none | port | DPS and defence filters |
| Consumed sections | `src/parser/Parser.ts` (`parseFlask`, `parseJewelery`, `parseCharmSlots`, `parseSpirit`, `parseTimelostRadius`) | 87 | `integration.test.ts` | client strings | Swallow property sections so they are not read as mods | none | port | Otherwise unknown modifiers |
| Waystones | `src/parser/Parser.ts` (`parseWaystone`) | 75 | `specs/Parser/mapParser.test.ts` | item lookup | Tier from data; revives, pack size, rarity, drop chance | none | port | Waystones are in scope |
| Maps, PoE 1 | `src/parser/Parser.ts` (`parseMap`, `parseBlightedMap`) | 29 | — | — | "Map Tier:" line, blighted maps | PoE1-only | drop | Not in PoE 2 |
| Modifier sections | `src/parser/Parser.ts` (`parseModifiers`, `parseStatsFromMod`, `transformToLegacyModifiers`, helpers) | 144 | `specs/Parser/modifiersParsers.test.ts` | stat matching | Group lines into mods by type (enchant, rune, implicit, skill, explicit) | none | port | Core |
| Advanced mod descriptions | `src/parser/advanced-mod-desc.ts` | 270 | `advanced-mod-desc.test.ts`, `specs/Parser/mods.ts` (474) | client strings | Parse `{ Prefix Modifier … (Tier: n) }` lines: type, tier, tags | none | port | Tiers drive default filters |
| Stat matching | `src/parser/stat-translations.ts` (without trade fallback) | 511 | `stat-translation.test.ts` (8 of 12 cases) | stat lookup | Match a line to a stat, resolve groups, parse rolls | CJK paren regex | port | Core |
| Stat matching, trade fallback | `src/parser/stat-translations.ts` (`trySecondaryParseTranslation`) | 30 | `stat-translation.test.ts` (4 cases) | trade-site data | Match stats missing from `stats.ndjson` via trade data | live dependency | port | With the trade-data fallback (Q2) |
| Stat sums | `src/parser/modifiers.ts` | 222 | `modifiersParsers.test.ts` | stat matching | Sum stats by mod type; mod types; roll translation | none | port | Filters read these sums |
| Quality and q20 | `src/parser/calc-q20.ts` | 206 | `integration.test.ts` | stat sums | Property bounds at 20% quality | none | port | DPS/defence filters |
| Base percentile | `src/parser/Parser.ts` (`calcBasePercentile`) | 36 | — | calc-q20 | Base defence roll percentile | only used for Emperor's Vigilance, absent from PoE 2 data | drop | No consumer |
| Rune socket count | `src/parser/Parser.ts` (`parseAugmentSockets`, `getMaxSockets`, `isArmourOrWeaponOrCaster`) | 149 | `augment.test.ts` (`parseAugmentSockets`, ~50) | item model | Current and normal rune sockets per item | none | port | Socket filter on rares |
| Rune identification | `src/parser/Parser.ts` (`applyAugmentSockets` core, `determineAugments`, `modifiedBfs`, `replaceHashWithValues`), `augment-builder.ts` (part), `utils.ts` | 284 | `augment.test.ts` (~478) | augment tables | Work out which runes are socketed from rune stats | imports item-editor state | port | In the MVP (Q3), without the item-editor state |
| Saved runes | `src/parser/Parser.ts` (fill part of `applyAugmentSockets`), `augment-builder.ts` (`getSavedAugments`) | 81 | `augment.test.ts` (~28) | config | Pretend empty sockets hold the user's saved runes | settings this tool will not have; UI state in parser | drop | Settings-UI feature |
| Item editor recalculation | `src/parser/calc-base.ts`, `Parser.ts` (`parseModifiersPoe2`) | 359 | — | stat sums | Recompute props after editing runes/quality in the UI | Electron/Vue plumbing (item editor) | drop | No item editor (Q4) |
| PoE 1 sections | `src/parser/Parser.ts` (influence, talisman tier, heist, Atzoatl, Mirrored Tablet, coffin, sentinel, synthesised, help-text categories) | 233 | — | — | PoE 1 item kinds | PoE1-only | drop | Not in PoE 2 |
| Expedition logbook | `src/parser/Parser.ts` (`parseLogbookArea`) | 48 | — | stat lookup | Logbook area mods | none (PoE 2 has logbooks) | port | MVP kind (Q13) |
| Trials and area level | `src/parser/Parser.ts` (`parseTrials`, `parseAreaLevel*`) | 57 | `sectionUnit.test.ts` (~78) | client strings | Djinn Barya, Inscribed Ultimatum | none | port | MVP kind (Q13) |

## Price-check filters (EE2)

| Unit | Upstream path(s) | Lines (approx) | Tests/fixtures | Depends on | Purpose (one line) | Flags | Proposal | Reason |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Filter model | `src/web/price-check/filters/interfaces.ts` | 235 | — | item model | `ItemFilters`, `StatFilter`, tags, internal trade ids | item-editor fields | port | Shared by filters and query |
| Item filters: entry and options | `filters/create-item-filters.ts` (`CreateOptions`, `createFilters` head) | 60 | `create-item-filters.test.ts` | filter model | Trade options (league, listing type, currency, collapse) and dispatch by kind | options double as settings | port | Config keys: smart defaults, stat roll range, collapse by account; the rest fixed (Q8) |
| Item filters: search by name/base/category | `create-item-filters.ts` (unique, base, `searchRelaxed`, cannon) | 45 | — | item lookup | Exact vs relaxed (category) search | none | port | Rares, magic, uniques |
| Item filters: currency and stackables | `create-item-filters.ts` (stack size, currency branch) | 25 | — | item lookup | Base-type search plus stock size | none | port | Currency and stackables |
| Item filters: waystones | `create-item-filters.ts` (`Map` branch) | 30 | — | item model | Base or unique waystone plus tier | none | port | Waystones |
| Item filters: gems | `create-item-filters.ts` (`createGemFilters`, `createUncutGemFilters`, `SPECIAL_SUPPORT_GEM`) | 110 | `specs/Parser/skillGem.test.ts` (filter cases) | item lookup | Gem level, quality, corrupted, uncut gem level range | PoE1 bits (awakened, Empower/Enlighten/Enhance, transfigured, gem sockets) | port | Without PoE 1 bits |
| Item filters: equipment props | `create-item-filters.ts` (quality, sockets, requirements, item level, unid, desecrated, corrupted, rarity, mirrored, sanctified, fractured, foil), `floorToBracket` | 200 | `create-item-filters.test.ts` (unid, ~82) | common | Item-level filters for equipment | none | port | Rares, magic, uniques, tablets |
| Item filters: PoE 1 kinds | `create-item-filters.ts` (beasts, invitations, metamorph, Atzoatl, Mirrored Tablet, tome, coffin, compass, heist, sentinel, gem links, influences, cluster jewels, Watcher's Eye, Agnerod) | 130 | — | — | PoE 1 item kinds | PoE1-only | drop | Not in PoE 2 |
| Item filters: trials | `create-item-filters.ts` (`createTrialsFilters`, ascendancy points) | 90 | `create-item-filters.test.ts` (~53) | parser trials | Djinn Barya, Inscribed Ultimatum | none | port | MVP kind (Q13) |
| Item filters: logbook | `create-item-filters.ts` (Expedition Logbook) | 12 | — | parser logbook | Logbook area level | none | port | MVP kind (Q13) |
| Item filters: editor state | `create-item-filters.ts` (`itemEditorSelection`, `tempAugmentStorage`) | 17 | — | item editor | Item editor state | Electron/Vue plumbing | drop | No item editor (Q4) |
| Exact stat filters | `filters/create-stat-filters.ts` (`createExactStatFilters`) | 200 | `create-stat-filters.test.ts` | pseudo, props | "Exact" preset: all mods, tier ≤ 2 on | Atzoatl/Mirrored Tablet branch (~10, dropped) | port | Presets |
| Default stat filters | `create-stat-filters.ts` (`initUiModFilters`, `finalFilterTweaks`) | 240 | `create-stat-filters.test.ts` | pseudo, props | Default preset: pseudo, props, hides and enables | none | port | Default search for rares/magic |
| Stat to filter | `create-stat-filters.ts` (`calculatedStatToFilter`, `shortRollToFilter`, roll helpers) | 320 | `pseudo/index.test.ts`, `item-property.test.ts` | util | Turn a stat sum into a filter with min/max range | none | port | Core |
| Empty-modifier pseudo | `create-stat-filters.ts` (`showHasEmptyModifier`, max mods by type/slot) | 104 | `create-stat-filters.test.ts` (mod counts) | common | "# Empty Modifier" filter for craftable items | none | port | Rares and magic |
| Category rules | `create-stat-filters.ts` (flask, crossbow, hide augments, enable all) | 67 | — | — | Per-category tweaks | none | port | Flasks/charms are magic items; crossbows |
| Category rules, PoE 1 and dead | `create-stat-filters.ts` (`applyClusterJewelRules`, unused `enableGoodRolledFilters`) | 47 | — | — | Cluster jewels; dead code | PoE1-only; dead code | drop | — |
| Stat filter glue | `create-stat-filters.ts` (context, imports, exports) | 42 | — | — | `FiltersCreationContext` | none | port | — |
| Pseudo stats | `filters/pseudo/index.ts` | 633 | `pseudo/index.test.ts` (318) | stat lookup | Totals (resistances, life, attributes, …) | none | port | Default search for rares |
| Item property filters | `filters/pseudo/item-property.ts` (without `filterBasePercentile`) | 549 | `pseudo/item-property.test.ts` (119) | calc-q20 | DPS, pDPS, eDPS, AR/EV/ES, crit, APS filters | none | port | Weapons and armour |
| Base percentile filter | `item-property.ts` (`filterBasePercentile`) | 17 | — | base percentile | Emperor's Vigilance only | PoE1-only | drop | Unique absent from PoE 2 data |
| Waystone property filters | `filters/pseudo/maps.ts` | 217 | `specs/Parser/items.ts` (`RareMap`, `Map8Mod`) | calc-q20 | Revives, pack size, rarity, drop chance; 8-mod filter | none | port | Waystones; Kalandra's copy is near-identical (see Kalandra) |
| Anointments | `filters/pseudo/anointments.ts` | 66 | — | stat lookup | Decode amulet anoint emotions; high-value oils | none | port | Rare amulets carry anoints |
| Missing-fractured rule | `filters/pseudo/missing-fractured-rules.ts` | 11 | `missing-fracture-rules.test.ts` (121) | — | Fractured item with no fractured mod marked | none | port | Cheap, tested |
| Pseudo helpers | `filters/pseudo/utils.ts` | 97 | — | stat lookup | Resolve stats by ref; "not" filters | none | port | Used by pseudo and presets |
| Atzoatl and Mirrored Tablet rules | `filters/pseudo/atzoatl-rules.ts`, `reflection-rules.ts` | 247 | — | — | Temple rooms, Mirrored Tablet | PoE1-only | drop | Not in PoE 2 |
| Presets | `filters/create-presets.ts` | 110 | — | item and stat filters | Build default and exact presets | none | port | Entry for a price check |
| Unique presets (Mageblood) | `filters/create-unique-filters.ts` | 148 | `specs/Parser/items.ts` (`Mageblood`) | pseudo | Special preset for one unique | none | port | With uniques (Q5) |
| Filter helpers | `filters/common.ts`, `filters/util.ts` | 129 | — | item model | Max useful item level, mod counts, roll rounding | none | port | Used throughout |
| Item editor filters | `filters/fill-augments.ts` | 168 | — | item editor | Apply edited runes to filters | Electron/Vue plumbing | drop | No item editor (Q4) |

Test helpers: `specs/helper.ts` (151) port; `specs/vitest.setup.ts` (172, Electron/config mocks) drop.

## Query building and trade client (EE2)

| Unit | Upstream path(s) | Lines (approx) | Tests/fixtures | Depends on | Purpose (one line) | Flags | Proposal | Reason |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Trade ids and constants | `src/web/price-check/trade/pathofexile-trade.ts` (`CATEGORY_TO_TRADE_ID`, `TOTAL_MODS_TEXT`, `CONVERT_CURRENCY`) | 88 | — | item model | Category and currency ids of the trade API | none | port | Query building |
| Request and response types | `pathofexile-trade.ts` (request, search, fetch, pricing types) | 263 | — | — | Trade API JSON shapes | none | port | Client |
| Query: status, name, type | `pathofexile-trade.ts` (`createTradeRequest`, 576–653) | 78 | none upstream | filter model | Listing type, currency, collapse, name/type/category | none | port | All kinds |
| Query: property filters | `pathofexile-trade.ts` (`createTradeRequest`, 654–879) | 200 | none upstream | filter model | Item level, quality, sockets, waystone tier, gem level, flags | PoE1 branches | port | All kinds |
| Query: property filters, PoE 1 / not MVP | `pathofexile-trade.ts` (heist, ultimatum, area level bits) | 26 | — | — | PoE 1 kinds, trials | PoE1-only | drop | Heist only; the ultimatum and area-level bits are ported with trials (Q13) |
| Query: internal stats | `pathofexile-trade.ts` (`createTradeRequest`, 885–1218) | 334 | none upstream | filter model | DPS/defence/empty-mod pseudo filters to trade filters | none | port | Rares, magic |
| Query: stat groups | `pathofexile-trade.ts` (`createTradeRequest`, 1219–1290; `buildFilterWithValue`, legacy duplicates) | 113 | none upstream | filter model | "and"/"not"/"count" stat groups, desecrated | none | port | Core |
| Search and fetch | `pathofexile-trade.ts` (`requestTradeResultList`, `requestResults`, `getMinMax`, `tradeIdToQuery`, `nameToQuery`) | 230 | `useTradeApi.test.ts` (80) | rate limiter | POST search, GET fetch in batches of 10 | `Host.proxy` (Electron), cache | port | Over reqwest; recorded fixtures |
| Listing tooltip | `pathofexile-trade.ts` (`parseFetchResult`, `parseMods`, `buildNameBlock`, `buildItemProps`, …; display types, `TradePropType`) | 591 | `pathofexile-trade.test.ts` (~70), `specs/docs/fetchResponses*.json` (3873) | — | Render a listing's item as a tooltip | UI | defer | M4 view; fixtures reusable as replays |
| Mageblood not-filter | `pathofexile-trade.ts` (`buildMageBloodNotFilter`) | 168 | — | unique presets | Exclude wrong Mageblood flask sets | none | port | With uniques (Q5) |
| Query glue | `pathofexile-trade.ts` (imports, exports, unrevealed-mods count) | 48 | `pathofexile-trade.test.ts` (~38) | — | — | none | port | — |
| Bulk exchange | `trade/pathofexile-bulk.ts` | 228 | none upstream | rate limiter | Exchange query and result for stackables | cache | port | Currency and stackables |
| Search orchestration | `trade/trade-api.ts`, `trade/bulk-api.ts` (paging, grouping logic) | 110 | `useTradeApi.test.ts` | search, bulk | How many results to fetch; collapse by account | — | port | Headless `check` needs it |
| Search orchestration, Vue | `trade-api.ts`, `bulk-api.ts` (composables, config reads) | 138 | — | — | Reactive state | Electron/Vue plumbing | drop | — |
| Rate limiter | `trade/RateLimiter.ts`, `trade/common.ts` (`adjustRateLimits`, `preventQueueCreation`, `RATE_LIMIT_RULES`) | 295 | none upstream | — | Track `X-Rate-Limit-*` rules and state; queue requests | seeds each limiter at 1 req / 5 s before headers | port | Redesign with state kept across restarts; with no known rules, one request at a time until headers arrive (Q12) |
| Search kind | `trade/common.ts` (`apiToSatisfySearch`, `tradeTag`, `TradeResponse`) | 42 | — | item model | Choose bulk exchange vs search | none | port | Stackables |
| Account type | `trade/common.ts` (`Account`) | 8 | — | — | Logged-in account | sign-in | drop | No sign-in |
| Result cache | `trade/Cache.ts` | 33 | — | `object-hash` | Cache search results for a TTL | none | own | Our own, with EE2's 5 minutes (decision 35) |
| Artificial slowdown | `trade/artificial-slowdown.ts` | 31 | — | Vue | Delay showing results | Electron/Vue plumbing | drop | UI-only |
| Leagues | `src/web/background/Leagues.ts` (fetch and filter) | 60 | — | trade client | League list from `api/trade2/data/leagues` | — | port | Validate the configured league |
| Leagues, Vue state | `Leagues.ts` (global state, retries) | 36 | — | — | — | Electron/Vue plumbing | drop | — |

## Reference prices (EE2)

| Unit | Upstream path(s) | Lines (approx) | Tests/fixtures | Depends on | Purpose (one line) | Flags | Proposal | Reason |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Price lookup id | `src/web/price-check/trends/getDetailsId.ts` (1–158) | 158 | — | item model | Map an item to its poe.ninja entry (gem level/quality, base, unique) | none | port | Reference prices for currency, uniques, gems |
| Unique variants | `getDetailsId.ts` (`getUniqueVariant`) | 189 | — | — | Variant names for uniques | mostly PoE1 uniques; unsure which apply | drop | Re-add per misprice, each with its fixture (Q15) |
| EE2 price file client | `src/web/background/Prices.ts` | 574 | `specs/web/prices.test.ts` (47) | EE2 proxy | Load EE2's proxied poe.ninja file | different format; EE2 server | drop | Own price service (decision 6) |
| Rare price prediction | `src/web/price-check/price-prediction/poeprices.ts` | 146 | — | poeprices.info | ML price for rares | PoE1-only service | drop | — |

## Kalandra

| Unit | Upstream path(s) | Lines (approx) | Tests/fixtures | Depends on | Purpose (one line) | Flags | Proposal | Reason |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Estimator | `renderer/src/web/price-check/trade/suggested-price.ts` (`inDivines`, `suggestPrice`, `weightedPrices`, `reliability`) | 130 | `renderer/specs/web/price-check/trade/suggested-price.test.ts` (242, 16 cases) | price file rates | Estimated value, range, reliability from listings | none | port | Decision 5 |
| Estimate text | `suggested-price.ts` (`suggestedPriceText`, `RELIABILITY_TEXT`) | 50 | — | Kalandra `Prices.ts` | Format value in div/chaos/exalted | UI, i18n keys | defer | M4 view |
| Value filters | `renderer/src/web/price-check/filters/value-filters.ts`, `jewel-stats.ts` | 258 | `filters/value-filters.test.ts` (463, 27 cases) | filter model | Smart defaults: valuable stats of rares, magic crafting bases, jewels, rings, rarity | `valuableSelected` setting | port | Decision 5 |
| Mismatched damage | `filters/mismatched-damage.ts` | 49 | in `value-filters.test.ts` | value filters | Leave out the worse of two damage kinds builds do not combine | none | port | Decision 5 |
| Waystone bonuses | `filters/waystone-modifiers.ts` (`isWaystoneBonus`, `BONUS_IDS`) | 17 | in `value-filters.test.ts` | value filters | Turn on a rare waystone's bonus filters | none | port | Decision 5 ("waystone search"); on top of EE2's `maps.ts` (Q6) |
| Waystone 8-mod filter | `waystone-modifiers.ts` (`manyModifiersFilter`) | 33 | `filters/waystone-modifiers.test.ts` (38) | — | "# Modifiers ≥ 8" filter | duplicates EE2 `maps.ts` | drop | EE2 version ported; retarget the test to it |
| Waystone props | `filters/pseudo/item-property.ts` (`mapProps`) | 186 | — | — | Same as EE2 `maps.ts` minus the 8-mod part | duplicate | drop | Comment-only differences |
| Hook points | `filters/create-stat-filters.ts`, `create-presets.ts`, `create-item-filters.ts` (calls, low-ilvl magic rarity filter) | 30 | — | value filters | Wire the extras into EE2's flow | Kalandra APIs differ (`STAT_BY_REF`) | port | Re-written against the EE2 port |
| Not-cannon filter | `filters/not-cannon.ts` | 36 | `filters/not-cannon.test.ts` (65) | — | Exclude Trarthan Cannons from crossbow searches | outside decision 5 list | drop | EE2 handles cannons (Q7) |
| Total resistance of a base | `filters/base-item-resistance.ts` | 55 | `filters/base-item-resistance.test.ts` (130) | pseudo | Magic base: total elemental res instead of one element | outside decision 5 list | port | Approved by the owner (Q7) |
| Price service: poe.ninja client | `priceService/price_service/ninja.py` | 178 | `tests/test_ninja.py` (250), `fixtures/ninja/*` (522) | — | Fetch leagues and overviews, one at a time; `Retry-After` | none | port | Decision 6 |
| Price service: transform | `price_service/transform.py` | 194 | `tests/test_transform.py` (262), `fixtures/price_file.json` | namespace map | Overviews to one price file in divines | none | port | Decision 6 |
| Price service: cycle | `price_service/service.py` (`build_league`, `run_cycle`, file names) | 97 | `tests/test_service.py` (205) | client, transform | All leagues, `index.json`, failed leagues keep old file | none | port | Decision 6 |
| Price service: schedule loop | `service.py` (`run_schedule`) | 30 | in `test_service.py` | — | Run forever every interval | Docker-driven | drop | Decision 14: run once, systemd timer |
| Price service: atomic write | `price_service/files.py` | 38 | `tests/test_files.py` (53) | — | Write files atomically | none | port | Readers never see half a file |
| Price service: entry | `price_service/__main__.py`, `__init__.py` | 101 | `tests/test_main.py` (173), `tests/support.py` (76) | all | Settings from env, logging | none | port | As a CLI with flags/config |
| Price service: history | `price_service/history.py` | 42 | `tests/test_history.py` (116) | — | Gzipped copy per hour for a later price history | none | defer | No consumer in MVP |
| Price service: deploy | `priceService/Dockerfile`, `compose.yaml`, `nginx.conf` | — | — | — | Docker and tunnel deploy | Docker | drop | NixOS module instead |

| Price file client | `renderer/src/web/background/Prices.ts` (Vue and Electron parts dropped) | 565 | `prices*.test.ts` (475) | price service files | Download and cache the league price file; currency rates in divines | Electron/Vue plumbing | port | Same format as the ported service (Q9) |
| Price service categories | `renderer/public/data/namespaceMap.json` (2.5 KB) | — | in price service tests | — | poe.ninja categories to fetch and their price-file sections | none | port | As a Rust table in `og-prices` (Q10) |
| Query tests | `renderer/specs/.../pathofexile-trade.test.ts`, `property-filters.test.ts` | — | 436 | query building | Cases for EE2-derived query building | none | port | EE2 has none (Q11); plus cases from requests recorded by hand |

## Changes from the M1 design review (2026-12-26)

From [ports/m1-data-and-parser](ports/m1-data-and-parser.md), approved by the owner:

- Drop `pickCorrectVariant` (no synced item has `disc`), the rune tables grouped by name (`augmentsToLookup`,
  `groupAugments`; only the trade-id index is used), `isArmourOrWeaponOrCaster` and `replaceHashWithValues`.
- The catalyst table becomes a constant instead of being read from the data.
- The trade-data fallback in base lookup is ported (as answer 2 says; the "Base lookup" row predates it).

## Changes from the M2 design review (2026-12-27)

From [ports/m2-trade-search](ports/m2-trade-search.md), approved by the owner:

- Kalandra's waystone flow is ported with the waystone bonuses: waystones get the default preset, the waystone
  properties run with the item properties, and the bonus switch runs in the value filters (EE2's flow never reaches
  it). The 8-modifier filter stays EE2's.
- Kalandra's reload-speed fix in the reload-time range is ported, with its 2 tests.
- The Vaal Beacons tablet line (missing in EE2) is added to the "uses remaining" rule, with Kalandra's data test.
- Waystone properties are sent with min and max, as Kalandra's property-filter tests expect; no gold.
- Dropped as unreachable: EE2's uncut-gem filters and logbook per-area preset.

Added with the gems and waystones (owner, 2026-12-27):

- Kalandra's item level cap in `hasCraftingValue`, with its 4 `create-presets.test.ts` cases.
- Kalandra's `parseWaystone` reading the trade site's copy (revives first).

## Changes from the M3 design review (2026-12-27)

From [ports/m3-prices-and-estimate](ports/m3-prices-and-estimate.md), approved by the owner:

- The category table lives in `og-core::prices` (replaces answer 10); `og-prices` depends on `og-core`.
- Dropped as dead under run-once: the service's ETag cache and last-good-copy fallback.
- Dropped as unreachable: EE2's lookup branches for waystones, non-unique bases, Filled Coffin, and unique flask and
  relic variants; uniques use their base as the variant.
- Dropped: the service's league list and multi-league cycle; it prices one league set by `--league`.
- New: a disk cache of the price file in the app.

## Stash prices (2026-12-28)

From Kalandra @ `584d817`, `app/renderer/src/web/stash-prices/`:

- Port: the listing-to-item-text conversion with its tests, the account search and the listing's place, the grid
  measures.
- Drop: finding the tab on the screen, its Vue views, its queue and settings.

## Owner answers (2026-12-26)

| # | Question | Answer |
| --- | --- | --- |
| 1 | Where the parser's game labels (`client_strings.js`) live | English constants in `og-core`; not synced |
| 2 | Trade-site data fallback | Port in the MVP |
| 3 | Rune identification | Port in the MVP |
| 4 | Item editor | Drop |
| 5 | Mageblood handling | Port with uniques |
| 6 | Waystone search | EE2's `maps.ts` plus Kalandra's bonus switch only |
| 7 | Kalandra `base-item-resistance.ts`, `not-cannon.ts` | Port the first; drop the second |
| 8 | Config keys | Smart defaults on/off, stat roll range, collapse by account; everything else fixed to upstream's defaults |
| 9 | Price file client | Port Kalandra's `Prices.ts` |
| 10 | `namespaceMap.json` | Port as a Rust table in `og-prices` |
| 11 | Query building tests | Port Kalandra's query tests and add recorded cases |
| 12 | Rate limiter before any headers | One request, then follow its headers |
| 13 | Trials and Expedition Logbooks | Port in the MVP |
| 14 | Anointments, flask and charm rules | Both in the MVP |
| 15 | Unique variant table | Drop; re-add per misprice |

## Totals

Code lines (approx), by proposal, after the owner's answers. Tests and fixtures listed separately.

| Area | Port | Drop | Defer | Total |
| --- | --- | --- | --- | --- |
| Game data (EE2) | 1,226 | 247 | 0 | 1,473 |
| Parser and item model (EE2) | 3,408 | 918 | 0 | 4,326 |
| Price-check filters (EE2) | 3,740 | 636 | 0 | 4,376 |
| Query building and trade client (EE2) | 2,257 | 239 | 624 | 3,120 |
| Reference prices (EE2) | 158 | 909 | 0 | 1,067 |
| Kalandra (estimator, extras, price client, price service) | 1,712 | 285 | 92 | 2,089 |
| **All** | **12,501** | **3,234** | **716** | **16,451** |

| Tests and fixtures | Port | Drop | Defer |
| --- | --- | --- | --- |
| EE2 parser (`specs/Parser`, incl. `items.ts` 1,671, `mods.ts` 474) | 4,049 | 91 | 0 |
| EE2 filters (`specs/web/price-check/filters`, `specs/helper.ts`) | 973 | 0 | 0 |
| EE2 trade (`pathofexile-trade.test.ts`, `useTradeApi.test.ts`, `fetchResponses*.json`, `prices.test.ts`) | 118 | 47 | 3,943 |
| EE2 data (`dataLoader.test.ts`, `specs/data/*.json` trade snapshots) | 40,714 | 0 | 0 |
| Kalandra (estimator, value filters, waystone, resistance, query tests, price client) | 1,784 | 65 | 0 |
| Kalandra price service (tests, support, fixtures) | 1,549 | 0 | 116 |

- Kalandra totals include the duplicate waystone code (219 lines) as drop.
- Deferred: the listing tooltip (an M4 view; its fixtures are reusable as replays), the result cache (added in M4, decision 35), the estimate
  text, price history.
- Upstream test gaps: EE2 bulk exchange and the rate limiter have no tests; we write them.
