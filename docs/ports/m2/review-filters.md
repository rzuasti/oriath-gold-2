# M2 review before: price-check filters (core, not pseudo)

Review before ([porting process](../../plan.md#porting-process), step 2, with input for 3–4) for EE2's
`price-check/filters/` core files, plus `calc-q20.ts` and `statSourcesTotal` / `translateStatWithRoll`.

- Upstream: Exiled Exchange 2 `a025aebe` (MIT). Paths under EE2's `renderer/`.
- Scope source: [port-scope](../../port-scope.md), "Price-check filters (EE2)" rows 68–85, 94–97 and owner answers 4,
  5, 7, 8, 13, 14.
- Not covered here: `filters/pseudo/*` (other reviewer), `trade/*` (query unit). Their interfaces are listed in §4.
- Rust model referenced: `crates/core/src/item.rs`, `crates/core/src/data/{items,stats}.rs`, `crates/core/src/parser/`.

## 1. Files read

| File | Lines |
| --- | --- |
| `src/web/price-check/filters/interfaces.ts` | 235 |
| `src/web/price-check/filters/create-item-filters.ts` | 720 |
| `src/web/price-check/filters/create-stat-filters.ts` | 1,030 |
| `src/web/price-check/filters/create-presets.ts` | 110 |
| `src/web/price-check/filters/create-unique-filters.ts` | 148 |
| `src/web/price-check/filters/common.ts` | 73 |
| `src/web/price-check/filters/util.ts` | 56 |
| `src/parser/calc-q20.ts` | 206 |
| `src/parser/modifiers.ts` (`StatCalculated`, `StatSource`, `StatRoll`: 1–23; `statSourcesTotal`: 98–129; `translateStatWithRoll`: 131–174; `EXPLICIT_MOD_TYPES`: 210–217) | 222 |
| `specs/web/price-check/filters/create-item-filters.test.ts` | 135 |
| `specs/web/price-check/filters/create-stat-filters.test.ts` | 129 |
| `specs/Parser/skillGem.test.ts` (filter cases 75–101) | 101 |
| `specs/web/price-check/trade/pathofexile-trade.test.ts` (createFilters use, 71–108) | 108 |
| `specs/helper.ts` | 151 |

Read for context (callers, consumers): `CheckedItem.vue:157-181` (the only real caller of `createPresets`; builds
the options), `PriceCheckWindow.vue:180-210` (config defaults), `trade/pathofexile-trade.ts:39-80`, `600-880`,
`1190-1265`, `1456-1505` (what the query reads), `trade/common.ts:47-49` (`tradeTag`), `parser/meta.ts`,
`parser/ParsedItem.ts:153-160`, `Parser.ts:2015-2040` (`getMaxSockets`), `pseudo/item-property.ts:1-30`, `186-425`,
Kalandra's forks of the same four files (diff only, for corroboration).

## 2. Review before

Verdicts: **carry**, **drop**, **change** (carry the behaviour, change the shape).

### Security (input: the parsed item, derived from untrusted clipboard text; and the synced data)

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| FS1 | Non-null assertions and unchecked indexing that throw on odd items or data: `ITEM_BY_REF("ITEM", unique.base)![0]` (unique search), `item.mapTier!`, `item.areaLevel!` (logbook, trials), `item.gemLevel!` (gems), `ASCENDANCY_POINTS[refName][points]` with a non-integer `points` → `undefined`. | `create-item-filters.ts:142`, `160`, `171`, `199`, `573-574`, `591-598`, `614`, `622`, `663-665` | change: `Option` everywhere; a missing value skips that filter (logged at debug) |
| FS2 | `stat.trade.ids[type]` can be `undefined` (8 stats have null ids; a stat may lack ids for this mod type), yet `StatFilter.tradeId` is typed `string[]`; the query then reads `tradeId[0]` / `tradeId.length`. | `create-stat-filters.ts:402-405`, `423-426`; `pathofexile-trade.ts:1200`, `1249` | change: a stat without trade ids for its type yields no searchable filter (shown, not searchable), never a crash |
| FS3 | `sources[0].contributes!.option!` (option stats), `filter.roll!` on `# uses remaining`, `s.stat.roll!.dp`, `ctx.item.statsByType.find(...)!`. | `create-stat-filters.ts:409`, `416`, `183-185`, `533`, `738-741`; `modifiers.ts:165` | change: `Option`; skip the tweak when absent |
| FS4 | `calcPropBase` does `statSourcesTotal(calc.sources)!`: a single source without `contributes` returns `undefined` and the `+=` throws. `calcPropBounds` does `source.contributes!`. | `calc-q20.ts:174`, `135-137` | change: a source without a roll contributes nothing |
| FS5 | Division that can reach 0 or ∞: `calcFlat` divides by `1 + incr/100` (−100% increased → ∞/NaN), and NaN/∞ would reach the JSON query. Goodness divides by `max-min` (guarded). | `calc-q20.ts:193`; `create-stat-filters.ts:493-496` | change: non-finite results drop the filter (and the goodness value is dropped anyway, FP5) |
| FS6 | Counts derived from item text can go negative or out of range: `4 - legacies.length` (Mageblood duplicates; a crafted text with > 4 legacies), `maxAmount - total` empty-modifier counts when an item has more mods than its slots. Then the query gets `min: -1`. | `create-unique-filters.ts:95`; `create-stat-filters.ts:928-934` | change: clamp at 0 (and to the 0–3 bounds for duplicates); add a test |
| FS7 | Positional lookup `INTERNAL_TRADE_IDS[12 + value]` with comments "KEEP AS 12"; an enum value out of range reads `undefined`. | `interfaces.ts:158-193`; `pseudo/item-property.ts:272-319`; `FilterModifierItemIsElemental.vue:42` | change: an enum of internal ids (FD3) |
| FS8 | No I/O, no URL building, no secrets in this unit. Filters are bounded by the parser limits (S1–S4 of M1): at most a few hundred stats. | — | carry |

### Efficiency

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| FE1 | `createPresets` builds every preset eagerly: `createFilters` twice and both stat-filter sets for craftable items, although one is shown. Cheap (tens of stats). | `create-presets.ts:75-108` | carry (build both; the UI switches without recomputing) |
| FE2 | Deep copies via `JSON.parse(JSON.stringify(...))` to avoid mutating Vue-reactive item state (Mageblood legacies) and to swap a roll (negate). | `create-unique-filters.ts:120-121`; `create-stat-filters.ts:652` | change: plain value copies (`StatSource`/`StatRoll` are `Copy` in Rust) |
| FE3 | `performance.mark` on each entry point (no matching `measure`). | `create-item-filters.ts:45`; `create-stat-filters.ts:45`, `257`; `create-unique-filters.ts:52` | drop |
| FE4 | Linear lookups in loops: `fixedStats.includes`, `INTERNAL_TRADE_IDS.includes`, `item.statsByType.find(ref)` per filter, `CLIENT_STRINGS.*_MODS.includes`. O(n²) with n ≈ 30. | `create-stat-filters.ts:446`, `460`, `738`; `pathofexile-trade.ts:1200` | carry (n is tiny); typed ids remove the `includes` on strings |
| FE5 | `explicitModifierCount` filters the modifier list three times. | `common.ts:53-73` | carry (one pass in Rust is natural) |

### Design and separation of concerns

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| FD1 | Options are built in Vue from widget config and `AppConfig()` (language, realm, preferred trade site → `useEn`; previous item's currency → `currency`). The filter files themselves do not read config. | `CheckedItem.vue:164-181` | carry the shape: `og-core` takes a plain options struct; the app fills it from the config file (Q8 keys) |
| FD2 | Trade options (league, listing type, currency, collapse, `listed`, `offline`, `onlineInLeague`) are copied into every preset's `ItemFilters.trade`. They are search options, not item filters; `offline` and `onlineInLeague` are never read. | `interfaces.ts:93-101`; `create-item-filters.ts:46-57` | change: a separate `TradeOptions` passed to the query builder; drop `offline`, `onlineInLeague` |
| FD3 | Internal pseudo ids (`item.total_dps`, `item.has_empty_modifier`, …) share the `tradeId: string[]` field with real trade ids; the query filters them out by string compare and special-cases them. Positional indexing for the elemental ones (FS7). | `interfaces.ts:158-193`; `pathofexile-trade.ts:885-1200` | change: `StatFilter` target is an enum: trade stat ids, or `Internal(InternalId)` |
| FD4 | `tag: type as unknown as FilterTag` casts a `ModifierType` into `FilterTag`; `veiled` and `sanctum` have no `FilterTag` member, so the tag is a string outside the enum. (Kalandra's fork adds `FILTER_TAG_BY_MODIFIER_TYPE` for this.) | `create-stat-filters.ts:429`; `interfaces.ts:207-235` | change: an exhaustive `From<ModifierType> for FilterTag` |
| FD5 | `hidden?: string` holds an i18n key (`"filters.hide_const_roll"`, …) but also drives logic: `enableAllFilters` skips hidden filters; uniques count visible filters; Mageblood uses a sentinel `"dont_hide_me"`; Kalandra's value filters read it. One key lacks the `filters.` prefix (`"hide_harvest_and_instilling"`). | `create-stat-filters.ts:136`, `737-765`, `790`, `800-806`, `849`, `873`, `896`, `947`; `create-unique-filters.ts:107`, `138-145` | change: `hidden: Option<HideReason>` enum; the UI words it; no sentinel (set Mageblood's duplicate filter visible directly) |
| FD6 | Item-editor state in the model and flow: `itemEditorSelection`, `tempAugmentStorage`, `editorAdded`, `fromAddedAugment`, `addedIncr`, `possibleCatalyst`, `FilterTag.AddedAugment`, `ModifierType.AddedAugment` remaps; commented-out `handleApplyItemEdits`. | `interfaces.ts:42`, `102`, `154`, `230`; `create-item-filters.ts:286-292`, `486-495`; `create-stat-filters.ts:403-405`, `424-426`, `722-730`, `767-776`, `881-882`; `create-presets.ts:81-94` | drop (owner Q4) |
| FD7 | `FiltersCreationContext.statsByType` is a mutable list that `filterItemProp` / `filterPseudo` / `mapProps` consume (`removeUsedStats`), so the order of calls decides which stats become plain filters. Implicit coupling, but it is the core mechanism. | `create-stat-filters.ts:33-38`, `107-126`, `258-325`; `pseudo/item-property.ts:446-447`; `pseudo/index.ts:428` | change: keep the "consume" semantics, make it explicit (a context that owns the remaining stats; each step takes what it uses) |
| FD8 | Uses globals: `CLIENT_STRINGS` (language-dependent), `CATALYST_TYPES`, `ITEM_BY_REF`, `getMaxSockets` from the parser. | `create-stat-filters.ts:27`, `29`, `465-478`, `722-730`; `create-item-filters.ts:5`, `142`, `199` | change: pass `&GameData`; `getMaxSockets` exposed by `og_core::parser::runes` (today private `max_sockets`, `runes.rs:52`) |
| FD9 | Stat-filter construction (`calculatedStatToFilter`) mixes three things: picking trade ids and text, tagging, and roll-range maths. The roll maths is shared with pseudo and item-property filters (`shortRollToFilter`, `percentRoll`). | `create-stat-filters.ts:347-665` | change: a `roll` module (range from roll, percent, dp, better, negate) used by all filter builders |
| FD10 | Two copies of the "# Empty Modifier" filter literal (exact: enabled; default: disabled + hidden). | `create-stat-filters.ts:201-226`, `687-713` | change: one constructor with a flag |
| FD11 | `createUniquePresets` re-checks `PRESET_UNIQUES` and throws twice ("item doesn't have unique presets", "not implemented"). | `create-unique-filters.ts:14`, `27-44` | change: a `match` on the ref name returning `Option<Presets>` |
| FD12 | `useEn` and `t()` choose between the localised `name` and the English `refName`; we are English only, so every `*Trade` name is `refName`. `searchExact` carries both a display and a trade name. | `create-item-filters.ts:694-696`; `interfaces.ts:12-18` | change: keep only trade names (ref names); display comes from the item |
| FD13 | For uniques the trade base name is `ITEM_BY_REF("ITEM", unique.base)[0].refName`, which is `unique.base` itself (looked up by ref). | `create-item-filters.ts:142`, `199` | change: use `unique.base` directly; no lookup, no FS1 |
| FD14 | Filters store `sources: StatSource[]` holding object references to modifiers and parsed stats (UI `SourceInfo.vue` and the logic read `source.modifier.info.*`, `source.stat.translation`). The Rust `StatSource` holds indexes into `Item::modifiers`. | `interfaces.ts:141`; `create-stat-filters.ts:169-172`, `303-305`, `409`, `437`, `453`, `464-478`, `514-518`, `533`, `616` | change: filter functions take `&Item` to resolve sources; filters keep `Vec<StatSource>` (indexes) |

### Simplicity (dead paths, PoE 1 leftovers, options nobody sets)

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| FP1 | PoE 1 kinds in `createFilters`: captured beasts, invitations, metamorph, divination cards, Charged Compass, Chronicle of Atzoatl, Mirrored Tablet, Forbidden Tome, Filled Coffin, blighted maps, heist blueprints/contracts, sentinels, gem linked/white sockets, influences, cluster jewel item level, Watcher's Eye, Agnerod. | `create-item-filters.ts:68-74`, `85-102`, `103-107` (div card, compass parts), `112-132`, `155-157`, `174-194`, `229-234`, `262-274`, `384-389`, `396-398`, `401-406`, `419-452` | drop (port-scope row 75) |
| FP2 | PoE 1 in stat filters: Atzoatl / Mirrored Tablet rules and the `"max"` sum mode they need, Necropolis mod type, synthesised and influences checks, Tincture, cluster/heist/sentinel exclusions, eldritch and synthesised tags, Delve / Veiled / Incursion mod-name tags, cluster jewel rules, Emperor's Vigilance base percentile. | `create-stat-filters.ts:22-23`, `57`, `61`, `80`, `86-88`, `95-98`, `120`, `142-149`, `283-285`, `396`, `437-440`, `463-482`, `670-674`, `810-841` | drop (rows 84, 88, 93) |
| FP3 | PoE 1 in the model: `FilterTag` Scourge, Synthesised, Eldritch, Shaper…Warlord, Delve, Unveiled, Incursion; `ItemFilters` `discriminator`, `socketNumber`, `linkedSockets`, `whiteSockets`, `influences`, `mapBlighted`, `heistWingsRevealed`, `sentinelCharge`; `INTERNAL_TRADE_IDS` `item.base_percentile`, `item.map_gold` (mapGold is commented out in the parser). | `interfaces.ts:30-33`, `38-40`, `60-63`, `67-69`, `91-92`, `160`, `187`, `213-228` | drop |
| FP4 | Gem PoE 1 / dead branches: transfigured + `discriminator` (all 1,025 GEM records have `transfigured: false`; no `tradeDisc` in the data), awakened (all false), `SPECIAL_SUPPORT_GEM` (Empower/Enlighten/Enhance: 0 records), gem sockets (`item.gemSockets`, PoE 1). Also `getDetailsId.ts` imports `SPECIAL_SUPPORT_GEM` only in comments. | `create-item-filters.ts:16-20`, `505-519`, `526-563` | drop (row 73) |
| FP5 | Dead code: `enableGoodRolledFilters` (eslint-disabled unused), hence `goodness` (computed, never read by in-scope code or Kalandra); `Suggestion`, `FilterDropdown` (unused types); `veiled.statRefs` (never read); `statSourcesTotal` `"count"` mode (no caller); `"max"` mode (Mirrored Tablet only); `calcPropPercentile` (base percentile, dropped); `OTHER_PSEUDO_STATS` (only `calc-base.ts`, the dropped item editor, uses it; `item-property.ts` inlines the same refs); `modsEqual` (already dropped in M1). | `create-stat-filters.ts:490-501`, `584`, `953-966`; `interfaces.ts:20-25`, `117-121`, `81`, `132`; `create-item-filters.ts:471-473`; `modifiers.ts:102-110`, `112-115`; `calc-q20.ts:51-92`, `144-155` | drop |
| FP6 | `createUncutGemFilters` is unreachable: uncut gems have `Rarity: Currency`, so the parser sets `Currency` and never `UncutGem` (EE2's own fixture expects `Currency`, `items.ts:366`). Uncut gems are found by their levelled record (`Uncut Skill Gem (Level 19)`, with `tradeTag`) and take the currency/stack path. The `skillGem.test.ts` case named "should call createUncutGemFilters" actually asserts it is *not* called (`gemLevel` undefined). | `create-item-filters.ts:62-64`, `580-602`; `specs/Parser/skillGem.test.ts:80-100` | drop the branch (see Q-F1); keep the test with an honest name |
| FP7 | Logbook preset is dead: `refName === "logbook here"` never matches ("logbooks aren't real anymore"). So `item.logbookAreaMods` (Rust `logbook_areas`) has no consumer in the filters; logbooks search by base + area level only. | `create-presets.ts:26-36`; `create-item-filters.ts:163-173` | drop the preset (see Q-F2) |
| FP8 | Options nobody sets in this tool (owner Q8 fixes them): `defaultAllSelected` (false → two `enableAllFilters` calls are dead), `activateStockFilter` (false → stack-size filter always disabled), `listingType` (`"securable"`), `currency` (null; EE2 keeps the previous item's currency, UI state), `useEn` (true). `exact` is internal (preset kind). | `create-presets.ts:17-20`; `create-item-filters.ts:30-39`, `75-84`; `create-stat-filters.ts:243-245`, `335-337` | change: drop the dead option paths; keep the stack-size filter, always disabled by default |
| FP9 | `applyFlaskRules` tests for "Gains no Charges during Flask Effect" (PoE 1 enkindling); the stat is not in the PoE 2 data, so the rule is "hide and disable every flask enchant". | `create-stat-filters.ts:843-853` | change: unconditional, or drop if PoE 2 flasks carry no enchant (Q-F5) |
| FP10 | Trarthan Cannon: `searchRelaxed` is set to the same base type as `searchExact`, so toggling it changes nothing; cannons always search by base. | `create-item-filters.ts:208-213` | change: cannons get no relaxed (category) search |
| FP11 | `maxUsefulItemLevel` table has `Map`, `Jewel`, `Tablet`, `AssassinCoin` = 1, a sentinel meaning "no item level filter". | `common.ts:9-22`; `create-item-filters.ts:393` | change: `Option<u32>`, `None` = no filter |
| FP12 | `hasCraftingValue` checks `isSynthesised`, `influences`, `ClusterJewel` (PoE 1, comments say so). `forAdornedJewel` checks `AbyssJewel` (PoE 1). | `common.ts:36-40`; `create-item-filters.ts:313-314` | drop those terms |
| FP13 | `percentRoll(x, -0, …)` and `+0` used to round bounds; `dp` typed `boolean` but carries `2` through `@ts-expect-error` and `2 as unknown as boolean`. | `create-stat-filters.ts:355-356`, `537-538`, `544-545`; `util.ts:1-14`; `pseudo/item-property.ts:380` | change: `round_down` / `round_up` helpers; `Dp` enum (see FC3) |
| FP14 | `ceilToBracket` is only used by cluster jewels; `floorToBracket` only by Atzoatl, cluster jewels and `getDetailsId.ts` (unique variants, dropped). | `create-item-filters.ts:698-720` | drop both |
| FP15 | Calc-q20 `CRIT_CHANCE.flat` is the only ref not wrapped in `stat()`, so it escapes the ref check; `RELOAD_SPEED.incr` is attack speed (used by the dropped editor only). | `calc-q20.ts:77`, `80-83` | drop with `OTHER_PSEUDO_STATS` (FP5); the D11 ref test covers the refs `item-property` inlines |
| FP16 | `ItemFilters.corrupted.exact`, `mirrored`, `sanctified`, `foil`, `fractured` encode query meaning indirectly: presence = item has it, `disabled` = the query adds "not X" (mirrored, sanctified) or does not add "foil"; `fractured: {value:false}` only exists in exact presets. The query (`pathofexile-trade.ts:805-878`) decodes this with nested conditions. | `create-item-filters.ts:316-382`; `pathofexile-trade.ts:805-878` | change: each flag as an explicit tri-state the query maps one to one (design, §6) |

### Scope

| # | Finding | Verdict |
| --- | --- | --- |
| FC1 | Data fields the filters need that M1 left out of the Rust data model: `BaseType.tradeTag` (640 records; stack-size filter and bulk exchange), `unique.fixedStats` (25 records; Variant tag), `Stat.better` (1 / −1 / 0), `StatTrade.option` (7 stats), `StatTrade.inverted` (6 stats), `StatMatcher.oils` (anointments, pseudo unit). | change: add them to `og_core::data` with their consumers (M1 design §3 said M2 adds them) |
| FC2 | Item-model fields upstream reads that Rust does not have, all PoE 1 or editor: `gemSockets`, `influences`, `isSynthesised`, `mapBlighted`, `sentinelCharge`, `heist`, `info.gem.{transfigured,awakened,normalVariant}`, `info.tradeDisc`, `ModifierInfo.addedIncr`, `ParsedStat.fromAddedAugment`, `generation: "eldritch"`, `ModifierType.{Necropolis,Scourge,AddedAugment}`, categories `Tincture`, `ClusterJewel`, `AbyssJewel`, `SanctumRelic`, `MemoryLine`, `Heist*`, `Invitation`, `MetamorphSample`, `DivinationCard`, `CapturedBeast`, `Sentinel`, `Voidstone`, `MetaGem`, `SupportGem`. | drop the branches that read them (FP1–FP4, FD6) |
| FC3 | The data has `"dp": 2` on one stat (`#% to Critical Hit Chance`, `stats.ndjson:829`), and the filters depend on it: `dp === 2` switches the default range to delta-based and fixes rounding at 2 decimals. M1 collapsed `dp` to `bool` (`data/stats.rs:62`). | change: `Stat::dp` becomes an enum (`None`, `Auto`, `Places(u8)`), or the filter code special-cases the stat; Q-F3 |
| FC4 | `GEM` set in `meta.ts` holds `Gem`, `MetaGem` ("Meta Gem"), `SupportGem` ("Support Gem"); the parser only ever sets `Gem` (rarity line), so the gem branch is `category == Gem && no tradeTag`. | change: test `ItemCategory::Gem` only |
| FC5 | Upstream checks the logbook by `refName === "Expedition Logbook"`; Rust has `ItemCategory::ExpeditionLogbook` but the data has the logbook twice (categories `ExpeditionLogbook` and `MapFragment`). | carry the ref-name check (as `parser/trials.rs:12` does) |
| FC6 | Everything else in the seven files is in scope per port-scope rows 68–85, 94–96. | carry |

## 3. Feature inventory

PS = port-scope row. "Open" items are listed as questions at the end.

### `createFilters` (item filters)

| Feature / branch | Where | Verdict | Basis |
| --- | --- | --- | --- |
| Entry; trade options copied in | `create-item-filters.ts:41-57` | port, without trade options (FD2) | PS 69, Q8 |
| Gem (`Gem` category, no `tradeTag`): base type search, corrupted (value, twice), quality (≥ 16 enabled), gem level (≥ 19 enabled) | `59-61`, `500-578` (minus FP4) | port | PS 73 |
| Uncut gem branch | `62-64`, `580-602` | drop (dead, FP6) | Q-F1 |
| Trials (`Currency` + `trials`): base, awarded ascendancy points, area level, Ultimatum hint (disabled); `ascendancyPointsByAreaLevel`, `areaLevelByAscendancyPoints` (the query uses the latter) | `65-67`, `604-692` | port | PS 76, Q13 |
| Stack size (has stack size or `tradeTag`): value or 1, disabled unless > 1 and `activateStockFilter` | `75-84` | port; always disabled by default (FP8) | PS 71 |
| Currency (and the logbook-free remainder): base type search | `103-111`, `133` | port | PS 71 |
| Waystone (`Map`): unique → name + base; else base + relaxed by category (enabled); tier filter | `137-162` | port (minus blighted) | PS 72 |
| Expedition Logbook: base + area level | `163-173` | port | PS 77 |
| Unique: name + base (`unique.base`) | `195-200` | port (FD13) | PS 70 |
| Other: base type; relaxed by category when the category has a trade id, disabled when `exact` or for Charm; Trarthan Cannon special | `201-227` | port (FP10) | PS 70 |
| Quality: flasks (shown at 20, enabled > 20); > 20 on weapons/armour/flask/charm (disabled on rares); charms (enabled ≥ 10) | `22-28`, `236-260` | port | PS 74 |
| Rune sockets: `available`, enabled when sockets > normal or corrupted | `276-285` | port | PS 74 |
| Requirement level ≤ 75 on rares with ilvl ≤ 75, default preset only, disabled | `294-308` | port | PS 74 |
| Corrupted filter (all rarities, not modifiable-locked, not waystones); `exact` for magic jewels | `310-330` | port | PS 74 |
| Rarity: magic jewels → magic; exact magic (not waystone/tablet/flask/charm) → magic; exact normal (not Idol of Estazunti) → normal; else non-unique | `332-366` | port | PS 74 |
| Mirrored, sanctified (enabled when present), not-fractured (exact only), foil (disabled) | `368-382` | port (FP16 shape) | PS 74 |
| Item level: capped by `maxUsefulItemLevel`, enabled only in exact, never for flask/charm; none for uniques, waystones, logbooks, categories capped at 1 | `391-417` | port | PS 74 |
| Unidentified: tier filter (enabled at tier ≥ 5) or flag (enabled on uniques) | `455-467` | port | PS 74 |
| Unrevealed (`isVeiled` → Rust `unrevealed`): count of `Veiled` modifiers, enabled on uniques; enables item level on non-uniques | `469-484` | port (drop `statRefs`, FP5) | PS 74 |
| PoE 1 kinds; editor state | see FP1, FD6 | drop | PS 75, 78 |

### Stat filters

| Feature / branch | Where | Verdict | Basis |
| --- | --- | --- | --- |
| `createExactStatFilters`: range = min(2, config) (waystones: config; tablets, relics: 0); unidentified uniques → implicits only, enabled; keep types (pseudo, fractured, desecrated, crafted, enchant, sanctum, skill; implicit unless fractured; explicit on magic/rare; crafted on flasks) | `create-stat-filters.ts:40-112` | port (minus FP2) | PS 79 |
| Exact: waystone props (`mapProps`), tablet pseudo (`# uses remaining`), per-stat filters; waystones hide non-property/pseudo/desecrated | `114-140` | port | PS 79, 89 |
| Exact: unhide all; enable explicit tier ≤ 2; disable desecrated/crafted; enable the rest (not properties); tablets enable all but implicits; fractured items skip explicits; `# uses remaining` pinned to its value | `151-187` | port | PS 79 |
| Missing-fractured rule | `189-199` | port (pseudo unit owns `applyMissingFracturedRules`) | PS 91 |
| Empty modifier filter (exact: enabled) | `201-226` | port (FD10) | PS 82 |
| Category rules: flask, crossbow not-cannon filter (visible in exact), enable all for charms/relics | `228-241` | port | PS 83, Q7, Q14 |
| `initUiModFilters`: range (normal items: 100), fractured/desecrated/crafted searched as explicit when an explicit id exists | `250-275` | port | PS 80 |
| Default: item properties (not Split Personality), pseudo (not for uniques with rune sockets) | `277-286` | port (minus Emperor's Vigilance) | PS 80 |
| Default: modifiable items also get fractured/desecrated/crafted filters with their own sources only | `288-313` | port | PS 80 |
| Default: unrevealed items → all stat filters disabled, veiled stats removed | `315-331` | port | PS 80 |
| `finalFilterTweaks`: flask rule; hide runes on uniques (but Morior Invictus, Darkness Enthroned; "Destroys all Augment Sockets…" stays visible); empty modifier (hidden); anointments on amulets and rings; hide fractured/desecrated/crafted with an explicit twin; skill-gem stat (enabled at ≥ 19); waystones hide non-property; tablets never hide `# uses remaining`; magic low-ilvl rarity filter; uniques/relics with ≤ 3 visible filters → enable all | `667-808` (minus FD6) | port | PS 80, 83, 90 |
| `calculatedStatToFilter`: trade ids by type, text by roll (`translateStatWithRoll`), option stats (Variant / Enchant tag), tags (Variant from `fixedStats` and Runemastered implicits, Mutated, Corrupted enchant), anointment oils | `385-488` | port (minus FP2 tags) | PS 81 |
| Roll range: percent 0 for locked magic and `Has # Charm Slot`; perfect-roll percent 0 on uniques, magic jewels/tablets, T1 fractured; bounds; default (delta-based on uniques and dp 2); min/max by `better`; reload-time override; negate swap | `489-600`, `631-665` | port | PS 81 |
| Hide constant rolls on uniques | `607-629` | port | PS 81 |
| `shortRollToFilter` (elemental DPS choices) | `347-383` | port | PS 81 |
| Max modifiers by slot (`# Prefix/Suffix Modifier allowed`), empty-modifier choice | `901-943`, `968-1024` | port | PS 82 |
| Goodness, `enableGoodRolledFilters`, cluster rules | FP5, FP2 | drop | PS 84 |

### Presets

| Feature / branch | Where | Verdict | Basis |
| --- | --- | --- | --- |
| Exact-only kinds: unidentified, normal, no craftable record and not unique, flask/relic/waystone/tablet/wombgift/assassin coin (non-unique), trial items | `create-presets.ts:38-68` | port (minus PoE 1 categories) | PS 94 |
| Mageblood preset | `70-72`; `create-unique-filters.ts` | port | PS 95, Q5 |
| Default preset; plus base-item (exact) preset when the item has crafting value and is not "likely finished" | `74-109`; `common.ts:24-51` | port | PS 94, 96 |
| Logbook per-area presets | `26-36` | drop (dead, FP7) | Q-F2 |
| Mageblood: all non-legacy stats, a "Duplicates: #" internal filter (bounds 0–3, min = 4 − distinct legacies), each legacy as an option filter without roll; enable all visible | `create-unique-filters.ts:47-148` | port (FS6 clamp, FD5) | PS 95 |

### Helpers and moved parser code

| Feature | Where | Verdict | Basis |
| --- | --- | --- | --- |
| `maxUsefulItemLevel`, `likelyFinishedItem`, `hasCraftingValue`, `explicitModifierCount` | `common.ts` | port (FP11, FP12) | PS 96 |
| `roundRoll`, `percentRoll`, `percentRollDelta`, `decimalPlaces` | `util.ts` | port (FP13) | PS 96 |
| `QUALITY_STATS`, `propAt20Quality`, `calcPropBounds`, `calcPropBase`, `calcFlat`, `calcIncreased` (with `inverted`) | `calc-q20.ts:14-50`, `94-142`, `157-206` | port | PS row "Quality and q20"; plan M2 |
| `OTHER_PSEUDO_STATS`, `calcPropPercentile` | `calc-q20.ts:51-92`, `144-155` | drop (FP5) | — |
| `statSourcesTotal` (sum mode), `translateStatWithRoll` | `modifiers.ts:98-174` | port (sum only) | plan M2 |

### Open questions for the owner

| # | Question | Proposal |
| --- | --- | --- |
| Q-F1 | `createUncutGemFilters` is unreachable (FP6); uncut gems price through the currency/bulk path by their levelled record. Port the dead function anyway? | Drop it; keep `skillGem.test.ts`'s 3 cases, renamed to what they check ("uncut gems search by base, no gem level") |
| Q-F2 | The logbook per-area preset is dead upstream (FP7), so nothing in the filters reads `Item::logbook_areas`. Keep parsing logbook areas (M1) for a later view, or drop the field? | Keep the field (cheap, tested); drop the preset; logbooks search base + area level |
| Q-F3 | `dp: 2` (FC3) changes rounding and range for `#% to Critical Hit Chance` and the crit property filter. Change `Stat::dp` from `bool` to an enum in `og_core::data` (touches M1 code), or hard-code that one stat in the filters? | Enum in the data model (`Dp::Places(2)`); one place, survives syncs |
| Q-F4 | Options fixed by Q8: confirm dropping `defaultAllSelected` (and its two "enable all" calls), `activateStockFilter` (stack size always starts disabled), carrying the previous item's currency, and `useEn` (always ref names) | Drop all four code paths |
| Q-F5 | Flask enchant rule (FP9): the enkindling stat is not in PoE 2; the rule becomes "hide every flask enchant". Do PoE 2 flasks ever show an enchant line? | Keep it unconditional (cheap, parity) |
| Q-F6 | Unidentified items, normal items, flasks, tablets and waystones get only the exact preset, so no "default" view exists for them. Parity? | Parity |
| Q-F7 | The magic low-ilvl `item.rarity_magic` filter (`create-stat-filters.ts:779-794`) is also one of Kalandra's hook points ("low-ilvl magic rarity filter"). Who owns it? | EE2's version here; Kalandra's hook changes its enable rule in the value-filters unit |

## 4. What this unit needs from other units

### From pseudo (`filters/pseudo/`, other reviewer)

| Function | Called from | Contract |
| --- | --- | --- |
| `filterItemProp(ctx)` | default preset (`create-stat-filters.ts:278`) | Adds DPS/defence/crit/APS/reload/spirit property filters; removes the stats it used from `ctx.statsByType`; uses `calc-q20` and `shortRollToFilter`, `calculatedStatToFilter`, internal ids |
| `filterPseudo(ctx)` | default preset (`281`), exact preset for tablets (`118`) | Adds pseudo totals; removes summed stats from `ctx.statsByType` |
| `mapProps(ctx)` | exact preset (`114`) | Waystone property filters + 8-mod filter (Kalandra test retargeted, PS 145) |
| `applyMissingFracturedRules(filters, explicitStats)` | exact preset (`198`) | Mutates the filter list |
| `decodeOils(calc)`, `applyAnointmentRules(filters, item)` | `calculatedStatToFilter` (`413`, `430`), `finalFilterTweaks` (`719`) | Oils need `StatMatcher.oils` (FC1) |
| `findAndResolveByRef(ref, type, category)`, `statToNotFilter({stat, type, disabled})` | crossbow rule (`862-871`) | Must return `Option`; "Cannot load or fire Ammunition" exists in the data (`stats.ndjson:1361`) |
| `propToFilter({ref, tradeId, roll, sources, disabled, hidden, dp}, ctx)` | Mageblood (`create-unique-filters.ts:96`) | Builds an internal-id filter (`item.duplicates`) |

Pseudo depends on this unit for: `FiltersCreationContext`, `calculatedStatToFilter`, `shortRollToFilter`,
`percentRoll`, `roundRoll`, `StatFilter`, `FilterTag`, internal ids, `ItemIsElementalModifier`, calc-q20.

### From query building (`trade/`)

- `CATEGORY_TO_TRADE_ID` (`pathofexile-trade.ts:39-80`): decides whether a relaxed (category) search exists
  (`create-item-filters.ts:214`). Belongs to the query unit; the filters need only "has a trade category".
- `tradeTag(item)` (`trade/common.ts:47-49`) is just `item.info.tradeTag` → `BaseType::trade_tag` (FC1).
- The query reads, from `ItemFilters`: search exact/relaxed (+ disabled), rarity, foil, item level (+ max),
  requirement level, quality, rune sockets, waystone tier, Ultimatum hint, gem level (+ max), area level, ascendancy
  points (via `areaLevelByAscendancyPoints`), unidentified, unidentified tier, corrupted (value, twice, exact),
  fractured, mirrored, sanctified, unrevealed (count), stack size; `trade.*`.
- From `StatFilter`: `tradeId`, `statRef` (special cases: "Legacy of", "#% increased effect",
  "Only affects Passives in # Ring"), `option.value`, `roll.min`/`max`/`tradeInvert`, `disabled`, `not`,
  `additionalInfo` (elemental choice rolls, empty-modifier counts). It ignores `hidden`, `text`, `tag`, `oils`,
  `sources`, `roll.default`/`bounds`/`value`/`dp`/`isNegated`.

### From data (`og_core::data`)

- Lookups by ref: `stat_entry_by_ref` (crossbow not-filter, pseudo), `items_by_ref` (no longer needed, FD13).
- New fields: FC1, FC3.
- Catalyst table (`parser::labels::CATALYSTS`) only fed the dropped `possibleCatalyst` (FD6): not needed.

### From the parser / item model

- `Item`: `base` (`ref_name`, `craftable`, `unique.base`, `unique.fixed_stats`, `trade_tag`), `rarity`, `category`,
  `item_level`, `requires.level`, `quality`, `quality_type` (only in `likelyFinishedItem`), `gem_level`,
  `stack_size.value`, `waystone.tier` (+ props for `mapProps`), `rune_sockets.{available,current,normal,empty}`,
  `area_level`, `trials.{number_of_trials,ultimatum_hint}`, `unidentified`, `unidentified_tier`, `corrupted.twice`,
  `unmodifiable`, `mirrored`, `sanctified`, `foil`, `fractured`, `unrevealed`, `modifiers` (info: type, generation,
  tier, name — name only for dropped PoE 1 tags), `stats` (`StatSum`), `is_modifiable()`.
- `ModifierType::is_explicit()` = `EXPLICIT_MOD_TYPES` (already in `item.rs:574`).
- Not read by the filters: `note`, `unknown_modifiers`, `requires.{str,dex,int}`, `stack_size.max`,
  `logbook_areas` (FP7), `armour`/`weapon` (read by pseudo's item-property only).
- `max_sockets(item)` (`parser/runes.rs:52`): needed as `pub(crate)` (unique gate before pseudo, `create-stat-filters.ts:280`).
- Category sets: weapon, armour (exist: `ItemCategory::is_weapon`, `is_armour`); new small sets: "quality useful"
  (flask, charm, weapon, armour), `MAGIC_ONLY_OR_UNIQUE_ITEM` (flask, charm in PoE 2), `CONSUMABLE_CRAFTABLE_ITEM`
  (map, tablet).

### From Kalandra (value filters, other unit)

- Hook points: after presets (`enableBaseItemLevel`, `totalResistanceOfBase`), in the stat filters
  (`enableValuableFilters`, `magicRarityFilter`). They read `hidden` and `isNegated`, so those stay in the model.
- Kalandra's fork of these files already makes several of the same changes (typed rarity value, `Veiled`/`Sanctum`
  tags, `FILTER_TAG_BY_MODIFIER_TYPE`, `ELEMENTAL_TRADE_IDS`, no `goodness`, `uniqueBaseTradeName`). Useful as a
  cross-check only; the port is from EE2 (decisions 5, 26).

## 5. Upstream tests

Case counts: `it` = 1; `it.each` = its rows.

| Spec file | describe / it | Cases | In scope | Notes |
| --- | --- | --- | --- | --- |
| `create-item-filters.test.ts` | "unidentified item tests": not unid → no filter; unid → flag, no tier; tiered → tier 4 | 3 | 3 | Built on `createTestItem()` (category `Unknown`, no rarity) |
| | "Should be enabled by default only on uniques" (magic, rare, unique) | 3 | 3 | |
| | "Should be enabled by default only on T5" (tiers 2–5) | 4 | 4 | |
| | "Ascendancy Points calcs": points by area level (Ultimatum ×10, Barya ×10) | 20 | 20 | Includes out-of-range 100 |
| | area level by points (Ultimatum ×6, Barya ×6, points 0–5) | 12 | 12 | Used by the query |
| `create-stat-filters.test.ts` | "item mod count tests": base by rarity (normal, magic, rare) | 3 | 3 | `__testExports.itemMaxModifiersBySlot(item, [])` |
| | "should change amount for items with stats that modify max mods" | 20 | 20 | Input is only `(statRef, roll.value)` pairs; includes clamping to 0 |
| `Parser/skillGem.test.ts` | "Create Filter for uncut gems" (skill, spirit, support) | 3 | 3 | Asserts `searchExact` set, `gemLevel` undefined (i.e. the uncut branch is *not* taken, FP6). Passes a dropped option `autoFillEmptyAugmentSockets`. The rest of the file was ported in M1 |
| `trade/pathofexile-trade.test.ts` | "unrevealed mods count": uses the count shown; drops the count when 0 | 2 | 2 | Query unit's tests, but they assert `createFilters` output on Heart of the Well: `veiled.value = 5`, `disabled = false` (unique). The 4 tooltip cases are deferred (listing tooltip) |
| `filters/missing-fracture-rules.test.ts` | `applyMissingFracturedRules` | 4 | 4 | Pseudo unit's file; called from the exact preset |
| **Total for this unit** | | **68** (+2 shared with query, +4 pseudo) | **all in scope** | None depends on dropped behaviour once FP6 is understood |

`specs/helper.ts` filter helpers to port as a Rust test-support module:

| Helper | Lines | Used by | Note |
| --- | --- | --- | --- |
| `createTestCreateOptions` | 21-43 | item filters, query tests | Shrinks to the options we keep (league, range, collapse) |
| `createTestItem` | 45-60 | item and stat filter tests, augment tests | `Item::new` on a dummy `BaseType` with `craftable: Unknown`; needs a `'static` test `BaseType` |
| `createParsedStat`, `createParsedModifier`, `makeCalcStat` | 62-130 | pseudo and item-property tests | Build `Modifier` + `StatSum` with index sources in Rust (sources must point into the item's `modifiers`) |
| `createFilterCreationContext` | 132-151 | pseudo tests | Mirrors the Rust context type |
| `createTestStatFilter` | 10-19 | pseudo tests | |

Untested upstream (write Rust tests, from the game fixtures in `crates/core/tests/fixtures/game/` and EE2's
`specs/Parser/items.ts` items): `createPresets` (which presets per kind), `createExactStatFilters`, `initUiModFilters`,
`finalFilterTweaks`, `calculatedStatToFilter` (option text, tags, ranges, negate, unique hide), `shortRollToFilter`,
Mageblood preset (fixture `Mageblood`, `items.ts:1627`), `util.ts` rounding, `common.ts`, calc-q20,
`statSourcesTotal`, `translateStatWithRoll`, the FS6 clamps. Pseudo's `index.test.ts` / `item-property.test.ts`
indirectly cover `calculatedStatToFilter` and calc-q20.

## 6. Notes for the Rust design

### What `ItemFilters` really holds

| Upstream field | Role | Rust |
| --- | --- | --- |
| `searchExact` `{name, nameTrade, baseType, baseTypeTrade}` | query input (trade names only, FD12); display names unused by the query | `Search { name: Option<String>, base_type: Option<String> }` (ref names) |
| `searchRelaxed` `{category \| baseType, disabled}` | query input + UI toggle | `relaxed: Option<Toggle<ItemCategory>>` (no base-type variant, FP10) |
| `rarity` `{value, disabled}` | query: `disabled` means "nonunique" | `Option<Toggle<RarityFilter>>`, `RarityFilter { Normal, Magic, NonUnique }` |
| `corrupted` `{value, twice, exact}`, `mirrored`, `sanctified`, `foil`, `fractured` | query flags with indirect encoding (FP16) | One enum per flag in query terms, e.g. `Corruption { Any, No, Yes { twice: Option<bool> } }`, `Flag { Any, No, Yes }`; settle the exact mapping with the query reviewer against `pathofexile-trade.ts:805-878` |
| Numeric: `quality`, `gemLevel`, `mapTier`, `itemLevel`, `stackSize`, `augmentSockets`, `areaLevel`, `awardedAscendancyPoints`, `requires.level`, `unidentifiedTier` | query input + UI toggle and edit | `Numeric { value: u32, max: Option<u32>, enabled: bool }`; `requires` → just `requires_level` |
| `unidentified` `{value: true, disabled}` | query flag | `Option<Toggle<()>>` or a bool toggle |
| `veiled` `{value, disabled, statRefs}` | query (count) | `unrevealed: Option<Numeric>`; drop `statRefs` |
| `ultimatumHint` | query | `Option<Toggle<UltimatumHint>>` |
| `trade` | search options, not filters | `TradeOptions` outside the presets (FD2) |
| Editor, PoE 1 fields | — | dropped |

### What `StatFilter` really holds

| Upstream field | Query input | UI / logic only | Rust |
| --- | --- | --- | --- |
| `tradeId: string[]` | yes | — | `target: Target { Stat(Vec<String>), Internal(InternalId) }`; empty → not searchable (FS2) |
| `not` | yes | — | `Target::Not(...)` or `not: bool` |
| `statRef` | special cases only | identity, rules by ref | `stat_ref: String` (or `&'d str` from `Stat`) |
| `option.value` | yes (`id|value`) | UI choice (elemental, empty modifier, legacy) | `option: Option<f64>` (empty-modifier and elemental choice as enums in `Extra`) |
| `roll.min`, `roll.max` | yes | UI edit; `""` is a Vue input artefact | `min: Option<f64>`, `max: Option<f64>` |
| `roll.tradeInvert` | yes | — | `invert: bool` |
| `disabled` | yes | UI toggle | `enabled: bool` |
| `roll.value`, `default`, `bounds`, `dp`, `isNegated` | no | UI slider and reset; Kalandra reads `isNegated` | `Roll { value, default: Range, bounds: Option<Range>, dp: Dp, negated: bool }` |
| `roll.goodness` | no | dead | drop (FP5) |
| `text` | no | display | `text: String` (matcher string, `#` placeholders kept) |
| `tag` | no | colour + rule logic | `FilterTag` enum (FD4), PoE 2 members only + `Veiled`, `Sanctum` |
| `hidden` | no | rule logic + UI | `Option<HideReason>` (FD5) |
| `sources` | no | UI source info, rule logic | `Vec<StatSource>` (indexes, FD14) |
| `oils` | no | UI (anointment icons) | `Option<[u8; 3]>` or `Vec<String>` per pseudo reviewer |
| `additionalInfo.elementalInfo` | yes (choice → roll) | UI | `Extra::Elemental([Roll; 4])` keyed by an enum |
| `additionalInfo.emptyModifierInfo` | yes | UI | `Extra::EmptyModifier { counts: [u32; 3] }` |
| `editorAdded` | no | editor | drop |

- Split the query part from the display part as two structs inside `StatFilter` (`search: StatSearch`,
  `view: StatView`) so the query builder's input is obvious and serialisable on its own (`oriath-gold check --json`).

### Shape and flow

- One entry point: `presets(item: &Item<'d>, data: &'d GameData, opts: &FilterOptions) -> Presets`, with
  `FilterOptions { search_stat_range: u32 }` (only the Q8 key that affects filters; collapse and league go to the
  query) and `Presets { active: PresetKind, presets: Vec<Preset> }`, `PresetKind { Default, BaseItem, Exact }`
  (EE2's ids are i18n keys).
- Kinds as a dispatch first, then shared steps: classify the item once (`Gem`, `Trial`, `Stackable/Currency`,
  `Waystone`, `Logbook`, `Unique`, `Equipment`), so the "return early" chain in `createFilters` becomes a `match`.
- Context: `FilterContext<'a, 'd> { item, data, range: u32, remaining: Vec<StatSum<'d>> or indexes, filters:
  Vec<StatFilter> }`; pseudo/props/map steps take `&mut` and consume from `remaining` (FD7). Prefer storing
  `remaining` as indexes into `item.stats` plus the few synthetic sums (initUiModFilters' re-typed and source-filtered
  copies) as owned values.
- Roll maths in one module (FD9): `round_roll`, `percent_roll`, `percent_roll_delta`, `fill_min_max(better)`,
  `negate`; keep EE2's `+ Number.EPSILON` and `Math.trunc` semantics (`f64::EPSILON`, `f64::trunc`) and pin them with
  tests (e.g. 2.3 boundary for 2 vs 1 decimals in `decimalPlaces`).
- `translate_stat_with_roll`: JS treats `roll.option` 0 as absent (`if (roll.option)`); 7 matchers have
  `value: 0`. Decide parity (`Some(0.0)` → treated as none) and test it. Keep the `BUG_STAT_ID` fallback as "no
  matcher" → use `matchers[0]` and log.
- `stat_sources_total`: sum only; one source returns its `contributes` as is (by value in Rust, so no aliasing);
  sources without `contributes` count as 1 (parity, `modifiers.ts:120`) — note that this "1" matters for flag stats.
- calc-q20: `QUALITY_STATS` as a const table, `prop_at_20_quality`, `calc_prop_bounds(total, refs, item, inverted)`,
  `calc_flat`, `calc_increased`; non-finite → `None` (FS5). Module home: `og_core::filters::q20` (only filters use
  it; M1 design said `item::q20`, either works).
- `trade.ids` lookup by mod type with the initUiModFilters remap (fractured/desecrated/crafted → explicit when an
  explicit id exists) as a named helper; Kalandra calls the same idea `SEARCHED_AS_EXPLICIT` / `hasTradeIdOfType`.
- Errors: building filters is infallible; missing data drops one filter with a `tracing::debug!`.
- Layering: all of this is `og-core` (no UI types); `og-ui` edits `enabled`, `min`, `max`, `option`, preset choice
  and returns actions; the hide reasons and tags are worded in `og-ui`.
- Deliberate differences to record in `architecture.md#provenance`: FS1–FS7 guards and clamps, FD2 trade options
  out of presets, FD3 typed internal ids, FD5 hide reasons, FD13 unique base name, FP6/FP7 dead branches removed,
  FP8 fixed options, FP9 flask rule, FP10 cannons, FP16 flag encoding, Q-F3 `dp`.
