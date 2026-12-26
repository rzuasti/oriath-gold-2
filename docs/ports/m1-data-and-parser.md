# M1 port: game data, item model and parser

Review before and design ([porting process](../plan.md#porting-process), steps 2–4) for M1. No Rust code yet.

## 1. Header

- Unit: M1 — game data loading, item model, item-text parser.
- Upstream: Exiled Exchange 2 `a025aebee21c7cda8076186806df482bba791204` (MIT), committed 2026-12-17.
- Scope: [port-scope](../port-scope.md), tables "Game data (EE2)" and "Parser and item model (EE2)", with the owner's
  answers.
- Date: 2026-12-26.
- Paths below are under EE2's `renderer/`.

Files read (`wc -l`):

| File | Lines |
| --- | --- |
| `src/assets/data/index.ts` | 670 |
| `src/assets/data/interfaces.ts` | 391 |
| `src/assets/client-string-loader.ts` | 11 |
| `public/data/en/client_strings.js` | 183 |
| `src/web/background/TradeData.ts` | 207 |
| `src/parser/Parser.ts` | 2276 |
| `src/parser/ParsedItem.ts` | 160 |
| `src/parser/meta.ts` | 183 |
| `src/parser/modifiers.ts` | 222 |
| `src/parser/stat-translations.ts` | 541 |
| `src/parser/advanced-mod-desc.ts` | 270 |
| `src/parser/calc-q20.ts` | 206 |
| `src/parser/magic-name.ts` | 47 |
| `src/parser/augment-builder.ts` | 117 |
| `src/parser/utils.ts` | 10 |
| `src/parser/index.ts` | 4 |
| `specs/Parser/*.test.ts` (12 files) | 1,995 |
| `specs/Parser/items.ts`, `mods.ts` | 1,671 + 474 |
| `specs/data/dataLoader.test.ts` | 59 |
| `specs/data/items.json`, `stats.json` (trade API snapshots) | 9,967 + 30,688 (212 KB + 967 KB) |
| `specs/helper.ts`, `specs/vitest.setup.ts` | 151 + 172 |
| `data/items.ndjson`, `data/stats.ndjson` (synced) | 4,574 + 3,109 records (1.8 MB + 1.1 MB) |

Not read: `src/parser/calc-base.ts` (item editor, dropped), the filters (M2).

## 2. Review before

Verdicts: **carry** (carry over), **drop** (do not carry over), **change** (carry the behaviour, change the shape).

### Security (item text from the clipboard is untrusted)

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| S1 | No size limit on the item text; every later step scales with it. | `Parser.ts:187-251` | change: reject text over a byte and line limit (`ParseError::TooLarge`; e.g. 32 KiB, 400 lines; real items are under 100 lines) |
| S2 | Rune identification builds the power set of the rune stats (`combinations`), then restarts the scan after each hit: O(2ⁿ·n). n is the number of `(rune)` stat lines, which the text controls. | `utils.ts:1-6`, `Parser.ts:1334-1352` | change: cap n (e.g. 12; real items have far fewer) and skip identification above it, with a `tracing` warning |
| S3 | `linesToStatStrings` tries every window `lines[start..=end]` of a section: O(n²) joins, each tried with up to 16 placeholder variants (regex replace + lookup). | `stat-translations.ts:39-75`, `85-171` | change: cap the window at the longest matcher in the data (4 lines today; computed at load) |
| S4 | Magic-name stripping looks up every contiguous word run of the name: O(w²) lookups. | `magic-name.ts:13-36` | change: bounded by S1; also cap words (e.g. 16) |
| S5 | Rune-value search recurses up to depth 7 over ≤ 8 options (≤ 8⁷ calls); gives up with `[]` (not `null`) when > 8 options. | `Parser.ts:2120-2161` | carry the limits; return `Option` (see T-diffs) |
| S6 | Errors are thrown and caught by one `try/catch` that maps every failure, bugs included, to `item.parse_error`. Throw sites: requirements (`Parser.ts:735`), mod info line (`advanced-mod-desc.ts:73`), invalid ending tag (`Parser.ts:1234`). | `Parser.ts:224-227` | change: typed `ParseError`; no panics |
| S7 | Unchecked indexing and non-null assertions that throw on odd input or odd data: `sections[0][2]` on empty text (`Parser.ts:192`), `sections[1]` with one section (`194`), `section[1].startsWith` with a one-line section (`553`), `ITEM_BY_REF(...)![0]` (`375-378`, `2202`, `2212`, `2240`), `CATALYST_TO_TAG[tag]` undefined (`935`), `trade.ids[rune][0]` on a stat without rune ids, e.g. a trade-fallback stat (`2176`), `source.contributes!` (`1942-1956`), `last!` (`advanced-mod-desc.ts:189`, `197`), `modType in stat.trade.ids` when `ids` is null — 8 stats have null ids (`stat-translations.ts:408`). | as listed | change: `get()`/`Option` everywhere; data invariants checked by tests |
| S8 | Numbers parsed with `Number()`/`parseInt` silently become `NaN` and are stored. | e.g. `Parser.ts:386`, `715`, `1709`, `1728` | change: a value that does not parse leaves the field `None` (logged at debug) |
| S9 | Regexes run on untrusted lines (`REQUIRES_LINE` with four `\D*` runs, markup `.+?`). Backtracking in JS. | `client_strings.js:181`, `Parser.ts:1843-1849` | carry: the `regex` crate is linear-time |

### Efficiency

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| E1 | Every lookup re-parses a JSON line of the ndjson text (`JSON.parse` per hit), found through an fnv1a hash, binary search and a collision check. | `index.ts:183-210`, `246-282` | change: parse once at start into structs; `HashMap` indexes |
| E2 | Rune and catalyst tables are found by substring search on the raw JSON (`'"craftable": {"category": "SoulCore"}'`, `'"tags": ["catalyst"'`), tied to the serializer's spacing. | `index.ts:374`, `388-391` | change: filter on fields |
| E3 | `trivial-merge` merges trade ids into the looked-up stat in place. Harmless in JS (fresh `JSON.parse`); would corrupt a shared table in Rust. | `stat-translations.ts:490-520` | change: merged ids into an owned value (`Cow`) |
| E4 | Placeholder variants rebuilt by regex per candidate string; `performance.mark` on every step. | `stat-translations.ts:107-171`; whole `Parser.ts` | change: one hand-written scan per candidate (see D3); drop the marks |
| E5 | `sumStatsByModType` is O(mods² × stats). | `modifiers.ts:25-91` | carry: small n, bounded by S1 |
| E6 | Every parse removes ZWSP and splits lines by regex; sections are copied when filtered. | `Parser.ts:230-251`, `215` | change: one owned string after ZWSP removal, sections as borrowed `&str` slices |

### Design and separation of concerns

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| D1 | Parser reads `AppConfig` (UI language) for the wrong-language error text. | `Parser.ts:44`, `557` | drop (with the language detector) |
| D2 | Parser imports the item editor: `useAugment` (Vue composable) and saved runes from the widget config. | `Parser.ts:45-46`, `1390-1425`; `augment-builder.ts:5-6`, `82-117` | drop (saved runes and editor are out of scope) |
| D3 | Magic-name stripping reads `AppConfig` for cmn-Hant word splitting. | `magic-name.ts:6`, `10-12` | drop |
| D4 | The data module pulls in Vue global state and Electron's `Host.proxy`, and starts a 30-minute network timer inside the data layer. | `index.ts:15`, `563-664`; `TradeData.ts:1-3`, `52`, `102`, `193-196` | change: `og-core` gets a pure `TradeData::from_api(items_json, stats_json)`; fetching and refresh live in M2's trade client and the app |
| D5 | Global mutable singletons (`export let ...`) swapped by `loadForLang`. | `index.ts:21-98` | change: one immutable `GameData` value passed by reference |
| D6 | Errors are i18n keys (`"item.unknown"`, `"item.wrong_language\|..."`). | `Parser.ts:226`, `347`, `556-561` | change: `ParseError` enum; the UI words it |
| D7 | `ParserState` scratch fields (`name`, `baseType`, `infoVariants`) leak into the frozen result. | `Parser.ts:124-128`, `223` | change: separate `ParseState` from the output `Item` |
| D8 | The item model carries UI types: `EditorItem` (icon, display string) in `augmentSockets.augments`. | `ParsedItem.ts:31-40`, `80-86`; `augment-builder.ts:34-80` | change: `SocketedRune { ref_name, socket_bound }` |
| D9 | `AddedAugment` mod type and `(added rune)` suffix exist only for text the item editor generates; never in game text. | `advanced-mod-desc.ts:8`, `225-227`; `Parser.ts:1215`, `1227`, `1899-1901`; `stat-translations.ts:31` | drop |
| D10 | `parseModifiersPoe2` is exported for the item editor. | `Parser.ts:1197-1264` | drop |
| D11 | Stat-ref validation is a global set filled by `stat()` at import time, checked at `init`, and only logged. | `index.ts:325-362`; `calc-q20.ts` | change: a unit test over all hard-coded refs |
| D12 | The parser output mutates shared data (`item.info.icon = ...`). | `Parser.ts:479`, `482` | drop (blighted maps, PoE 1) |

### Simplicity

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| P1 | `pickCorrectVariant` needs `disc`; no record in the synced data has it (0 of 4,574). The step never changes anything. | `Parser.ts:494-537` | drop (see Q1) |
| P2 | Quality for rings, amulets, jewels and charms is read only because `parseFlask` tests a string for truthiness (`if (isParsed)` is always true), so it runs `parseQualityNested` on every section it is offered. Load-bearing bug. | `Parser.ts:1455-1468` | change: an explicit quality step ("read quality and catalyst type from the first remaining section with a `Quality:` line") |
| P3 | Logbook: the faction stat is pushed, then `shift()`ed away; it only gates the section. | `Parser.ts:1155-1185` | carry the behaviour without the push/shift (see Q3) |
| P4 | Dead code: `parseVaalGemName` (`760-786`), `parseRuneforged` no-op (`1622-1635`), commented trade-id check (`1885-1896`), `TRADE_STAT_BY_STAT_ID` (`index.ts:95`, `645-649`), `HIGH_VALUE_AUGMENTS_HARDCODED` (`index.ts:28`), `TAG_TO_CATALYST` (`index.ts:417-433`), `modsEqual` (`modifiers.ts:176-191`, used only by the library widget), `ITEM_RUNEFORGED`. | as listed | drop |
| P5 | Data exported only for UI widgets or the item editor: `ITEMS_ITERATOR`, `*_NS_NAMES`, `STATS_ITERATOR`, `GROUPED_AUGMENTS`, `AUGMENT_DATA_BY_AUGMENT`, `ITEM_DROP`, `APP_PATRONS`. | `index.ts:21-27`, `61-83`, `436-561` | drop |
| P6 | PoE 1 leftovers in the item model and parser: influences, synthesised, talisman tier, heist, Atzoatl, Mirrored Tablet, coffin, sentinel, blight, metamorph, beasts, voidstone, gem sockets, `Map Tier:`, eldritch implicits (`EATER_IMPLICIT`, `EXARCH_IMPLICIT`, `ELDRITCH_MOD_R*`), `Scourge`/`Necropolis` mod types, base percentile. | `Parser.ts` (per scope); `ParsedItem.ts:13-20`, `50`, `58`, `61`, `72`, `77`, `87-91`, `98-101`, `111-114`; `advanced-mod-desc.ts:46-69`; `modifiers.ts:199-200` | drop |
| P7 | `CORRUPTED_IMPLICIT` and `CORRUPTED_MODIFIER` are the same string; `_$REF` and `_$` are the same in English. | `client_strings.js:61`, `66` | change: one constant each |
| P8 | Fire, cold and lightning property lines are three copies of the same block; `weaponCHAOS` is never set. | `Parser.ts:1039-1098`; `ParsedItem.ts:58` | change: one helper; drop the field |
| P9 | `magicBasetype`'s trade fallback fakes a category equal to the item's name (`forceCraftable`) just to pass a truthiness check. | `magic-name.ts:30-34`; `index.ts:614-618` | change: test membership in the trade item set |
| P10 | Catalyst tables from the data duplicate a hard-coded tag table; normal and refined catalysts carry the same 13 tags in the same order. | `index.ts:388-416` | change: one constant table; a data test checks it |
| P11 | `isArmourOrWeaponOrCaster` is used only by `calc-base.ts` (item editor). `replaceHashWithValues` only builds editor display strings. | `Parser.ts:2080-2118`, `2244-2250` | drop |
| P12 | Rune effect categories in the data include `TowerShield` and `Claw`; no item category has those strings (`TowerShield` is `"Shield"`), so those effects never match. | `data/items.ndjson`; `meta.ts:68` | carry for parity (see Q4) |

### Scope

| # | Finding | Verdict |
| --- | --- | --- |
| C1 | Everything in scope builds without out-of-scope code once D1–D3, D8–D10 are removed. | — |
| C2 | The trade fallback (in scope) reaches the network through `TradeData.ts`. The parser side needs only the two lookup sets; the fetch is M2's. | change (D4) |
| C3 | `calc-q20.ts` has no consumer in the parser once base percentile is dropped; its consumers are M2 filters (`item-property.ts`, `maps.ts`). `statSourcesTotal` and `translateStatWithRoll` are likewise M2-only. | carry in M1 (scope says so); their tests arrive with the M2 filter tests |
| C4 | Category strings in the data are not limited to `ItemCategory`: 53 `craftable.category` values, several unknown to the enum (`SoulCore`, `Omen`, `Active Skill Gem`, …); the TS string enum holds them anyway. | change: see §3 |

## 3. Data shape

### Fields the in-scope code uses

`items.ndjson` (4,574 records; namespaces ITEM 2,635, GEM 1,025, UNIQUE 914):

| Field | Used by | Keep |
| --- | --- | --- |
| `name`, `refName` | lookups by name; 4 uniques differ (`Byrnabas`, `Splinter of Lorrata` ×2, `The Road Warrior`); 14 nameless UNIQUE records | yes (nameless records are not indexed) |
| `namespace` | lookups | yes |
| `craftable.category` | category, modifiable check | yes |
| `unique.base` | unique variant by base, category of uniques | yes |
| `map.tier` | waystone tier (16 records) | yes |
| `augment[]`: `categories`, `string`, `values`, `tradeId`, `socketBound` | rune identification (312 records, 540 lines; 9 lines have `tradeId: null`) | yes |
| `tags` | catalysts only (replaced by a constant, P10) | no |
| `tradeTag` | M2 (`getDetailsId`, bulk exchange) | M2 adds it |
| `icon`, `w`, `h`, `armour`, `gem`, `unique.fixedStats` | UI, base percentile, filters | no (M2 adds `fixedStats` with its consumer) |
| `disc` | variant pick | absent from the data (P1) |

`stats.ndjson` (3,109 records: 3,062 stats, 47 groups holding 108 stats; 5,745 matchers):

| Field | Used by | Keep |
| --- | --- | --- |
| `ref` | lookup by ref, sums, rune checks; unique across records | yes |
| `matchers[]`: `string`, `advanced`, `negate`, `value` | matching, rolls, options; every match string is unique across records (5,691) | yes |
| `matchers[].oils` | anointments (M2) | M2 adds it |
| `dp` (`true`, or `2` once) | decimal rolls | yes, as `bool` |
| `trade.ids` (map of mod type → ids; null for 8 stats) | match check, resolvers, rune trade ids | yes |
| `trade.option`, `inverted`, `count`; `better` | filters (M2) | M2 adds them |
| `resolve.strat`, `resolve.test` | groups: `select` 30, `trivial-merge` 14, `filter` 1, `only-type` 1, `with-ref` 1 (no `percent-merge`, `flag-merge`) | yes, the five in use |
| `id`, `fromAreaMods` | map-check widget | no |

### Rust types (`og_core::data`)

Serde types mirror the JSON (camelCase), keeping only the fields above; serde ignores the rest.

```rust
pub enum Namespace { Item, Unique, Gem }

pub struct BaseType {
    pub name: String,
    pub ref_name: String,
    pub namespace: Namespace,
    pub craftable: Option<Craftable>,      // { category: ItemCategory }
    pub unique: Option<UniqueBase>,        // { base: String }
    pub map: Option<MapInfo>,              // { tier: u8 }
    pub augment: Vec<RuneEffect>,          // default empty
}
pub struct RuneEffect {
    pub categories: Vec<ItemCategory>,     // unknown strings dropped at load (see below)
    pub string: String,
    pub values: Vec<f64>,
    pub trade_id: Option<Vec<String>>,
    pub socket_bound: bool,
}

pub struct Stat {
    pub stat_ref: String,                  // "ref"
    pub matchers: Vec<StatMatcher>,
    pub dp: bool,                          // true or a number in the JSON
    pub trade: StatTrade,                  // { ids: TradeIds } (null → empty)
}
pub struct StatMatcher { pub string: String, pub advanced: Option<String>, pub negate: bool, pub value: Option<f64> }
pub type TradeIds = BTreeMap<ModifierType, Vec<String>>;

pub enum StatEntry { Single(Stat), Group(StatGroup) }      // untagged
pub struct StatGroup { pub resolve: Resolver, pub stats: Vec<Stat> }
pub enum Resolver {                                         // tagged by "strat"
    Select { test: Vec<Option<String>> },
    Filter { test: Vec<Option<String>> },
    WithRef { test: Vec<Option<String>> },
    OnlyType { test: Vec<Option<BTreeMap<ModifierType, String>>> },
    TrivialMerge,
}

pub struct GameData {
    items: Vec<BaseType>,
    items_by_name: HashMap<(Namespace, String), Range<u32>>, // by refName and by name
    stats: Vec<StatEntry>,
    stat_by_match: HashMap<String, u32>,                      // matcher.string and .advanced
    stat_by_ref: HashMap<String, u32>,
    runes_by_trade_id: HashMap<String, Vec<(u32, u16)>>,      // (item, augment line), SoulCore items only
    max_matcher_lines: usize,                                 // 4 today; bounds S3
}
pub struct TradeData {                                        // trade-site fallback (owner Q2)
    items: HashSet<String>,                                   // entries' `type` and `text`
    stats: HashMap<String, TradeIds>,                         // entry text → ids by group
}
```

- `ItemCategory` (in `og_core::item`) covers every category string in the data plus `Gem` and `Currency` (set from the
  rarity line), with `as_str()` returning EE2's string (M2's trade ids key on it). An unknown string deserializes to
  `ItemCategory::Unknown`; a data test fails on any unknown string so a sync flags it. For rune effect categories,
  unknown strings (P12) are dropped at load rather than mapped to `Unknown`, so they can never match an item.
- Resolver `test` strings stay strings: they mix categories (`Body Armour`), sets (`ARMOUR`, `WEAPON`), a rarity
  (`Unique`) and ref names (`Sandstorm Visage`).
- Item lookup returns `&[BaseType]`: the whole run for UNIQUE (records with one name and several bases), the first
  record otherwise (EE2's `commonFind` rule, `index.ts:197-207`). Runs are contiguous in the data (checked); a test
  keeps it so.
- Name and ref name share one map (`name` ≠ `refName` for 4 records only); a test checks no key maps to two runs.

### Embedding and loading

- `include_str!` both files from `data/` (`concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/...")`).
- `GameData::embedded() -> Result<GameData, DataError>` parses once; `GameData::from_ndjson(items, stats)` is the same
  path for tests with small hand-written tables (replaces EE2's mocks).
- The daemon loads it at start and keeps it in a `static OnceLock<GameData>`, so parsed items can borrow it as
  `'static` and cross threads. `oriath-gold parse` loads it per run.
- `DataError` (thiserror): JSON error with file and line number; duplicate match string or ref; unknown resolver.
- Memory (estimate, to measure in the port): about 0.85 MB of kept strings plus ~40k `String`/`Vec` headers and
  ~15k map entries → roughly 2–4 MB heap; the 2.9 MB of embedded text stays in the binary's read-only data. Parse time
  expected in the tens of ms.
- `TradeData::from_api(items_json, stats_json) -> Result<TradeData, DataError>`: pure, takes the bodies of
  `/api/trade2/data/items` and `/api/trade2/data/stats`. M2 fetches them, caches them on disk and decides when to
  refresh (EE2: at start, then every 30 min while used; replaced only when both sets grew — `TradeData.ts:137-187`).

### Game labels as constants (`og_core::parser::labels`)

- About 75 `&str` constants from `client_strings.js` used by in-scope code (rarities, property prefixes, flags, mod
  info words, waystone and trial lines, `UNSCALABLE_VALUE`, `GRANTS_SKILL`, `HYPHEN`) plus a 13-entry catalyst table
  (quality type, words from the 15 `*_TAG` labels). PoE 1 keys, chat and log regexes are not carried.
- Regexes in the English file (`client_strings.js:141-182`): none uses lookbehind or backreferences.

| Label | Pattern | In Rust |
| --- | --- | --- |
| `ITEM_SUPERIOR`, `ITEM_EXCEPTIONAL` | `^Superior (.*)$` | `strip_prefix`, no regex |
| `FLASK_CHARGES` | `^Currently has \d+ Charges$` | prefix/suffix + digits check, no regex |
| `MODIFIER_INCREASED` | `^(.*)% Increased$` | `strip_suffix`, no regex |
| `UNIDENTIFIED` | `^Unidentified(?:\s*\(Tier\s*(?<tier>\d+)\))?$` | `regex` |
| `MODIFIER_LINE` | named groups `type`, `name`, `tier`, `rank` | `regex` (supports `(?<name>…)` syntax) |
| `REQUIRES_LINE` | `^Requires: \s*(?:Level[^\d,]*(?<level>\d+))?\D*…` | `regex` |

Patterns in parser code:

| Pattern | Where | In Rust |
| --- | --- | --- |
| Stat value with range: `(?<value>(?<!\d\|\))[+-]?\d+(?:\.\d+)?)(?:\((?<min>.[^)-]*)(?:-(?<max>[^)]+))?\))?` | `stat-translations.ts:118` | **lookbehind** `(?<!\d\|\))`: the `regex` crate lacks it. A hand-written scanner (one pass, also simpler than 16 regex replaces). It must also match a number whose sign is rejected, e.g. `)+5` yields `5`, as JS does. |
| Markup `<<set:.+?>>`, `<(if:.+?\|elif:.+?\|else)>{(.+?)}` | `Parser.ts:1843-1849` | `regex` (lazy quantifiers supported; `{` escaped) |
| `[^\d/]`, `[^\d]` (stack size, damage) | `Parser.ts:832`, `1018` | char filters, no regex |

- Regexes compiled once in `LazyLock`s. New dependency: `regex` (workspace). No `fancy-regex`.

## 4. Item model (`og_core::item`)

```rust
#[derive(Serialize)]
pub struct Item<'d> {
    pub rarity: Option<Rarity>,                     // Normal | Magic | Rare | Unique
    pub category: ItemCategory,                     // Unknown when unresolved
    pub base: Cow<'d, BaseType>,                    // Owned only for trade-fallback bases
    pub item_level: Option<u32>,
    pub requires: Option<Requirements>,             // level, str, dex, int
    pub quality: Option<u32>,
    pub quality_type: Option<QualityType>,          // catalyst kind
    pub armour: Option<ArmourProps>,                // ar, ev, es, block, ward
    pub weapon: Option<WeaponProps>,                // physical, elemental, fire, cold, lightning (averages),
                                                    // crit, aps, reload, spirit
    pub gem_level: Option<u32>,
    pub stack_size: Option<StackSize>,              // value, max
    pub waystone: Option<WaystoneProps>,            // tier, revives, pack_size, magic/rare_monsters, drop_chance,
                                                    // item_rarity, monster_rarity, effectiveness
    pub rune_sockets: Option<RuneSockets>,          // empty, current, available, normal,
                                                    // runes: Vec<Option<SocketedRune>>
    pub area_level: Option<u32>,
    pub trials: Option<Trials>,                     // number_of_trials, ultimatum_hint
    pub logbook_areas: Vec<Vec<Modifier<'d>>>,
    pub unidentified: bool,
    pub unidentified_tier: Option<u32>,
    pub corrupted: Option<Corruption>,              // { twice: bool }
    pub unmodifiable: bool, pub mirrored: bool, pub sanctified: bool,
    pub fractured: bool, pub unrevealed: bool, pub foil: bool,
    pub note: Option<String>,
    pub modifiers: Vec<Modifier<'d>>,
    pub stats: Vec<StatSum<'d>>,
    pub unknown_modifiers: Vec<UnknownModifier>,    // text, mod_type
}
pub struct Modifier<'d> { pub info: ModifierInfo, pub stats: Vec<ParsedStat<'d>> }
pub struct ModifierInfo {
    pub mod_type: ModifierType, pub generation: Option<Generation>, pub name: Option<String>,
    pub tier: Option<u32>, pub rank: Option<u32>, pub tags: Vec<String>, pub roll_incr: Option<f64>,
}
pub struct ParsedStat<'d> { pub stat: Cow<'d, Stat>, pub matcher: usize, pub roll: Option<Roll> }
pub struct Roll {
    pub value: f64, pub min: f64, pub max: f64, pub option: Option<f64>,
    pub dp: bool, pub unscalable: bool, pub legacy: bool,
}
pub struct StatSum<'d> { pub stat: Cow<'d, Stat>, pub mod_type: ModifierType, pub sources: Vec<StatSource> }
// `modifier` and `stat` index into `Item::modifiers` and that modifier's `stats`.
pub struct StatSource { pub modifier: usize, pub stat: usize, pub contributes: Option<StatRoll> }
pub enum ModifierType {
    Pseudo, Explicit, Implicit, Crafted, Enchant, Veiled, Fractured, Rune, Sanctum, Desecrated, Skill,
}
pub enum Generation { Prefix, Suffix, Corrupted, Mutated }
```

- `Cow<'d, Stat>`: borrowed from `GameData`; owned for trade-fallback stats and `trivial-merge` results (E3).
- `StatSource` holds indexes, not references: no self-reference, cheap to serialize.
- Serialize: `Option`s skipped when `None`; `Stat` serialized as `{ ref, trade_ids }`, `BaseType` as
  `{ name, ref_name, namespace }`, so the JSON stays readable.
- Helpers carried with the model: category sets from `meta.ts` (weapon, armour, martial, gem, shield, …, minus PoE 1
  members), `is_modifiable` (`ParsedItem.ts:153-160`), `stat_sources_total`, `translate_stat_with_roll`, `apply_incr`
  (`modifiers.ts`, `advanced-mod-desc.ts:238-270`) and q20 math (`og_core::item::q20`, from `calc-q20.ts`).

Mapping from `ParsedItem.ts` (lines 42-130):

| EE2 field | Rust | |
| --- | --- | --- |
| `rarity`, `category`, `itemLevel`, `requires`, `quality`, `qualityType`, `gemLevel`, `areaLevel`, `note`, `unidentifiedTier` | same, snake_case | keep |
| `info` | `base` | rename |
| `armourAR/EV/ES/BLOCK/RW` | `armour: ArmourProps` | group |
| `weaponCRIT/AS/PHYSICAL/ELEMENTAL/FIRE/COLD/LIGHTNING/RELOAD/SPIRIT` | `weapon: WeaponProps` | group |
| `weaponCHAOS` | — | drop (never set) |
| `mapTier`, `mapPackSize`, `mapItemRarity`, `mapRevives`, `mapDropChance`, `mapMagicMonsters`, `mapRareMonsters`, `mapMonsterRarity`, `mapEffectiveness` | `waystone: WaystoneProps` | group |
| `mapGold` | — | drop (commented out upstream) |
| `augmentSockets` (`augments: EditorItem[]`) | `rune_sockets` (`runes: Option<SocketedRune>`) | rename, trim (D8) |
| `stackSize`, `trials`, `logbookAreaMods` | `stack_size`, `trials`, `logbook_areas` | keep |
| `isUnidentified`, `isCorrupted`, `isUnmodifiable`, `isMirrored`, `isSanctified`, `isFractured`, `isFoil` | `unidentified`, `corrupted`, `unmodifiable`, … | rename |
| `isVeiled` | `unrevealed` | rename (PoE 2 term for "Desecrated Prefix/Suffix" placeholders) |
| `newMods`, `statsByType`, `unknownModifiers` | `modifiers`, `stats`, `unknown_modifiers` | rename |
| `rawText` | — | drop (caller has the text; only P1 read it) |
| `basePercentile`, `mapBlighted`, `talismanTier`, `gemSockets`, `influences`, `sentinelCharge`, `isSynthesised`, `heist` | — | drop (PoE 1 / dropped units) |
| `ParserState.name`, `baseType`, `infoVariants` | `ParseState` only | split (D7) |
| `ModifierInfo.hybridWithRef`, `addedIncr`; `ParsedStat.fromAddedAugment` | — | drop (never set / D9) |
| `ModifierType.Scourge`, `Necropolis`, `AddedAugment`; `generation: "eldritch"` | — | drop (P6, D9) |

## 5. Parser design (`og_core::parser`)

### Modules

| Module | Holds | From |
| --- | --- | --- |
| `parser` (mod.rs) | `parse`, `ParseError`, `ParseState`, the ordered step list and the section loop | `Parser.ts:49-251` |
| `parser::labels` | English constants, catalyst table, compiled regexes | `client_strings.js` |
| `parser::sections` | limits (S1), ZWSP removal, line split, `--------` sections, "cannot use item" merge | `Parser.ts:187-251` |
| `parser::header` | name plate, missing item class (meta gems), markup, Superior/Exceptional, magic names | `Parser.ts:539-627`, `1590-1620`, `1838-1852`, `2252-2255`; `magic-name.ts` |
| `parser::lookup` | base resolution incl. unique by base and trade fallback; category from data | `Parser.ts:301-381`; `index.ts:571-643` |
| `parser::properties` | item level, requirements, note, flags (unidentified, corrupted, unmodifiable, mirrored, sanctified, foil, fractured), armour, weapon, caster, quality step (P2), consumed sections (flask, jewellery, charm slots, spirit, radius), stack size, elemental added | `Parser.ts` (per scope rows) |
| `parser::gems` | gem level and quality | `Parser.ts:788-815` |
| `parser::waystones` | waystone section | `Parser.ts:392-465` |
| `parser::trials` | trials, area level, logbook areas | `Parser.ts:1149-1195`, `1692-1747` |
| `parser::modifiers` | modifier sections, mod type suffixes, `{ … }` info lines, grouping | `Parser.ts:1266-1320`, `1854-1918`; `advanced-mod-desc.ts:1-236` |
| `parser::stats` | lines → candidate strings, placeholder scan, lookup, group resolvers, roll parsing, trade fallback | `stat-translations.ts` |
| `parser::sums` | stat sums by mod type | `modifiers.ts:25-96` |
| `parser::runes` | socket counts, max sockets table, rune identification, value search | `Parser.ts:844-886`, `1322-1388`, `2015-2078`, `2120-2242`; `augment-builder.ts:8-32` |

### Public API

```rust
pub fn parse<'d>(text: &str, data: &'d GameData, trade: Option<&'d TradeData>) -> Result<Item<'d>, ParseError>;

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("item text is too large ({bytes} bytes, {lines} lines)")]
    TooLarge { bytes: usize, lines: usize },
    #[error("not an item: no item class or rarity line")]
    NotAnItem,
    #[error("unknown item: {name}")]
    UnknownItem { name: String },
    #[error("malformed {what} line: {line}")]
    Malformed { what: &'static str, line: String },   // requirements, modifier info (see Q2)
}
```

- Pipeline kept as upstream's: an ordered list of steps, each `Section(fn(&[&str], &mut ParseState) -> Outcome)` or
  `Whole(fn(&mut ParseState) -> Result<(), ParseError>)`; each section is consumed by at most one step, each section
  step consumes at most one section (`Parser.ts:204-221`). Order and repeats (modifiers ×5, logbook ×3) carried as is;
  the dropped steps are removed from the list.
- `ParseState` has `Default` and public-in-crate fields, so unit tests call single steps on partial state as EE2's
  `__testExports` tests do.
- Trade fallback plugs in as the `trade` argument: base lookup (`index.ts:571-643`), magic names (P9) and
  `trySecondaryParseTranslation` (`stat-translations.ts:346-365`) consult it when the synced data has no match. No
  I/O in `og-core`; `None` disables the fallback.
- Logging: `tracing` at debug for skipped values and unknown modifiers; never the whole item text above debug.

### Upstream tests per part

Case counts: `it` = 1; `it.each` = its rows.

| Part | Spec file | In scope | Dropped |
| --- | --- | --- | --- |
| `sections` | `parsers.test.ts` (`itemTextToSections`) | 9 | 0 |
| `header` | `skillGem.test.ts` (`isItemMissingItemClass`, uncut and meta gems via `parseClipboard`) | 7 | 3 filter cases move to M2 (`createFilters`) |
| `header` | `magic-name.test.ts` | 4 (en) | 8 (cmn-Hant) |
| `properties` | `parsers.test.ts` (`parseWeapon` 4, `parseArmour` 3, `parseRequirements` 9 + 1 en regex) | 17 | 5 (non-English requirement lines) |
| `properties` | `sectionUnit.test.ts` (unidentified) | 5 | 0 |
| `properties` | `fractureParsers.test.ts` | 2 | 0 |
| `waystones` | `mapParser.test.ts` | 6 | 0 |
| `trials` | `sectionUnit.test.ts` (`parseTrials`) | 16 | 0 |
| `modifiers` | `advanced-mod-desc.test.ts` (6 `it.each` × 40 mods from `mods.ts`) | 240 | 0 |
| `modifiers` | `modifiersParsers.test.ts` (9 + 17 e2e, 6 unit) | 32 | 0 |
| `stats` | `stat-translation.test.ts` (8 matching + 4 trade fallback) | 12 | 0 cases; call-count assertions dropped |
| `runes` | `augment.test.ts` (`determineAugments` 4, BFS 11, `parseAugmentSockets` 7, `applyAugmentSockets` 6) | 28 | 1 (`getSavedAugments`) |
| whole parse | `integration.test.ts` (bow DPS, sceptre spirit, armour, charm quality, `filter` resolver, Mageblood) | 6 | 0 |
| `data` | `dataLoader.test.ts` | 2 (empty-list case retargeted to the trade-id index) | 0 |
| `data` | `example.test.ts` | 1 (`init` → "embedded data loads") | 1 (`1 + 2`) |
| **Total** | | **387** | **18** (3 of them move to M2) |

No upstream tests: `sums` (beyond the integration cases), `item::q20`, stack size, consumed sections, logbook,
quality type. Added tests: data invariants (§3), hard-coded stat refs exist (D11: q20 refs, `Grants Skill: Parry`,
`Raise Shield`, `Spear Throw`, `Allocates #`, `Legacy of #`, `# uses remaining`, `Adds # to # … Damage`), limits
(S1–S4), the P2 quality cases, a logbook fixture.

## 6. Test port plan

- Fixtures:
  - `specs/Parser/items.ts` (32 items with expected values) and `mods.ts` (40 mods) → Rust consts in
    `crates/core/tests/fixtures/{items,mods}.rs`, with the port header (Q5). Expected values become struct literals
    next to each text.
  - `specs/data/items.json`, `stats.json` → `crates/core/tests/fixtures/trade/`, loaded with `TradeData::from_api`.
    EE2 loads them in every parser test (`vitest.setup.ts:95-112`), so the Rust test helper passes them to every
    whole-item parse to keep parity.
  - `specs/helper.ts` (`createTestItem`, `makeCalcStat`, `createParsedStat`) → a test-support module; the filter
    helpers in it wait for M2.
- Where tests live: step-level cases as `#[cfg(test)]` modules next to each step (they need crate-private access);
  whole-item cases in `crates/core/tests/parser.rs`.
- Mocks: `stat-translation.test.ts` mocks the lookup functions. Rust builds a tiny `GameData::from_ndjson` and
  `TradeData::from_api` from the same stats; assertions on how often a lookup ran are dropped (implementation detail).
- Dropped and why: non-English requirement lines and cmn-Hant magic names (English only); saved runes (D2); the
  `1 + 2` example. Moved: three uncut-gem filter cases (M2 filters).
- Deliberate differences to record in `architecture.md#provenance` at the port: S1–S4 limits, S6/S8 error handling,
  P1 (variant pick dropped), P2 (explicit quality step), P9, D8/D9 model changes, BFS returning `None` instead of
  `[]` (the two "should not infinite loop" cases then expect `None`).
- `oriath-gold parse [file]` (already a stub in `crates/app/src/main.rs:30-31`, `47-48`):
  1. read the file or stdin, at most the S1 limit + 1 byte;
  2. load the embedded `GameData` (no trade data in M1; M2 passes its cached `TradeData`);
  3. `parse`, then print `serde_json::to_string_pretty(&item)`; on `ParseError`, print it to stderr and exit non-zero.
  - Tested through a `parse_command(text) -> Result<String, …>` function on two fixtures (one item, one error).
  - Hence `Item` and everything in it derive `Serialize` (with the compact `Stat`/`BaseType` serializers of §4).
- Nit outside this port: `crates/core/src/parser.rs:1` says the game copies with Ctrl+Alt+C; decision 27 made it
  Ctrl+C.

## 7. Owner answers (2026-12-26)

Design approved with these answers.

| # | Question | Answer |
| --- | --- | --- |
| Q1 | Drop units nothing in scope uses (`pickCorrectVariant`, rune tables grouped by name, `isArmourOrWeaponOrCaster`, `replaceHashWithValues`) | Drop; a data test fails if `disc` appears after a sync |
| Q2 | A requirements or `{ … }` line that does not match | Skip the line and log it; recorded as a difference |
| Q3 | Logbook faction stat | Parity: area mods only |
| Q4 | Rune effects for `TowerShield` and `Claw` | Map `TowerShield` to the shield category in the parser; recorded as a difference. `Claw` stays unmatched (no such items) |
| Q5 | Fixtures and trade snapshots | Rust consts with the port header; commit the snapshots |
