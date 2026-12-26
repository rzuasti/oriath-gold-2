# M2 review before: pseudo filters (EE2) and Kalandra filter extras

Review before (`docs/plan.md` "Porting process", step 2) for one M2 area. No Rust code. Format follows `docs/ports/m1-data-and-parser.md` §2.

- EE2 `a025aebe` (MIT); paths under `renderer/src/web/price-check/filters/` unless stated.
- Kalandra `32381f70` (AGPL-3.0); paths under `renderer/src/web/price-check/filters/` unless stated.
- Scope: `docs/port-scope.md` rows "Pseudo stats" … "Pseudo helpers", "Atzoatl and Mirrored Tablet rules" (EE2) and
  "Value filters" … "Total resistance of a base", "Hook points", "Query tests" (Kalandra), with owner answers 6, 7, 8,
  11, 14.
- Verdicts: **carry**, **drop**, **change** (carry the behaviour, change the shape).
- Provenance column: **K-orig** = Kalandra-original code; **EE2-inh** = Kalandra copy of EE2 code (port from EE2, MIT).

## 1. Files read

### EE2

| File | Lines | How |
| --- | --- | --- |
| `pseudo/index.ts` | 633 | full |
| `pseudo/item-property.ts` | 566 | full |
| `pseudo/maps.ts` | 217 | full |
| `pseudo/anointments.ts` | 66 | full |
| `pseudo/utils.ts` | 97 | full |
| `pseudo/missing-fractured-rules.ts` | 11 | full |
| `pseudo/atzoatl-rules.ts` | 197 | skimmed: every rule is commented out (76 commented `{ ref` lines, 0 live) |
| `pseudo/reflection-rules.ts` | 50 | skimmed: every rule is commented out (15 commented, 0 live) |
| `create-stat-filters.ts` | 1030 | hook parts: 1-330 (exact, UI filters), 660-800 (`finalFilterTweaks`) |
| `create-presets.ts` | 110 | full (diffed against Kalandra) |
| `create-item-filters.ts` | 720 | item-level part (391-420), diffed against Kalandra |
| `common.ts`, `util.ts` | 73 + 56 | full |
| `interfaces.ts` | 235 | `StatFilter`, `StatFilterRoll`, `INTERNAL_TRADE_IDS`, `FilterTag` (85-235) |
| `src/parser/calc-q20.ts` | 206 | full (consumer side; not yet in Rust) |
| `specs/web/price-check/filters/pseudo/index.test.ts` | 318 | full |
| `specs/web/price-check/filters/pseudo/item-property.test.ts` | 119 | full |
| `specs/web/price-check/filters/missing-fracture-rules.test.ts` | 121 | full |

### Kalandra

| File | Lines | How | Provenance |
| --- | --- | --- | --- |
| `value-filters.ts` | 222 | full | K-orig (`magicRarityFilter` reshapes EE2's inline filter, `create-stat-filters.ts:785-793`) |
| `jewel-stats.ts` | 36 | full | K-orig |
| `mismatched-damage.ts` | 49 | full | K-orig |
| `waystone-modifiers.ts` | 50 | full (`isWaystoneBonus`, `BONUS_IDS` in scope) | K-orig |
| `base-item-resistance.ts` | 55 | full | K-orig |
| `create-stat-filters.ts` | 861 | full diff vs EE2 (714 diff lines) | EE2-inh + K edits |
| `create-presets.ts` | 88 | full diff vs EE2 | EE2-inh + K edits |
| `create-item-filters.ts` | 446 | diff vs EE2 (added lines only) | EE2-inh + K edits |
| `pseudo/index.ts` | 457 | diff vs EE2 | EE2-inh + K edits |
| `pseudo/item-property.ts` | 684 | diff vs EE2, `mapProps` diffed vs EE2 `maps.ts` | EE2-inh + K edits |
| `pseudo/anointments.ts` | 47 | diff vs EE2 | EE2-inh + K edits |
| `pseudo/missing-fractured-rules.ts` | 10 | diff vs EE2 (one comment removed) | EE2-inh |
| `../preset-options.ts` | 25 | line 23 (`valuableSelected`) | K-orig |
| `specs/web/price-check/filters/value-filters.test.ts` | 463 | full | K-orig |
| `specs/web/price-check/filters/base-item-resistance.test.ts` | 130 | full | K-orig |
| `specs/web/price-check/filters/waystone-modifiers.test.ts` | 38 | full | K-orig |
| `specs/web/price-check/trade/pathofexile-trade.test.ts` | 246 | test names and assertions | K-orig |
| `specs/web/price-check/trade/property-filters.test.ts` | 190 | full | K-orig |
| `specs/web/price-check/filters/pseudo/anointments.test.ts` | 110 | full (extra: EE2 has no anointment test) | K-orig |
| `specs/web/price-check/filters/pseudo/index.test.ts` | 351 | test names, 2 new cases | EE2-inh + K cases |
| `specs/web/price-check/filters/pseudo/item-property.test.ts` | 120 | test names and cases | K-orig |
| `specs/web/price-check/filters/missing-fracture-rules.test.ts` | 66 | test names | K rewrite of EE2 |
| `specs/helper.ts` (`createTestCreateOptions`), `specs/present.ts` | 161 + 7 | parts | K-orig |

Also checked: `data/stats.ndjson` and `data/items.ndjson` in this repo (every hard-coded ref below, oils indices,
emotion items); `crates/core/src/item.rs`, `crates/core/src/data/{stats,items}.rs` (field mapping).

## 2. Review before

### Security (input: the parsed item, derived from clipboard text; the synced data)

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| PS1 | Non-null assertions on data lookups: `pseudoStatByRef(rule.pseudo)!` (a missing pseudo stat crashes the price check). | `pseudo/index.ts:396`; `pseudo/maps.ts:209` | change: look up once at start; a rule whose pseudo stat is missing is skipped with a `tracing` warning; a data test asserts all exist (Kalandra already skips: `pseudo/index.ts:253-254`) |
| PS2 | `source.contributes!` and `filter.roll!` assertions; `roll` is optional on filters built from option stats. | `pseudo/index.ts:375-377`, `438`, `455-473`, `522-529`; `pseudo/item-property.ts:319`; `pseudo/anointments.ts:31` (`sources[0]`), `60` (`oils!`) | change: `Option`; skip sources without `contributes` (Kalandra does: `pseudo/index.ts:227-228`) |
| PS3 | Division by zero gives `NaN`; JS comparisons with `NaN` are false, so a weapon with an elemental value and no attack speed gets eDPS/pDPS *enabled* by accident (`edps/dps < 0.15` false). Attribute ratio `attrFilters[2]/attrFilters[0]` likewise. | `pseudo/item-property.ts:308-310`, `336-340`; `pseudo/index.ts:472` | change: guard `dps > 0` / `top > 0` explicitly; keep upstream's outcome where defined |
| PS4 | Sorting by `roll.value` with `b - a`; in Rust `partial_cmp().unwrap()` would panic on `NaN`. | `pseudo/index.ts:438`, `455` | change: `f64::total_cmp` |
| PS5 | `throw new Error("Multiple to_all_res filters")`: unreachable (one rule in that group). | `pseudo/index.ts:486-488` | drop (one rule → no group needed, see PP3) |
| PS6 | `decodeOils` maps indices with `EMOTIONS[idx]`: an index ≥ 13 or a non-number yields `undefined` in the list. Data today: 960 matchers on `Allocates #`, indices 0-12 only. | `pseudo/anointments.ts:44-48` | change: decode to `Option<Vec<Emotion>>`; `None` if any index is invalid (Kalandra drops the whole list when one oil is unknown, `anointments.ts:31-33`); data test: every `oils` decodes |
| PS7 | `findAndResolveByRef` throws on a missing ref; `percent-merge`/`flag-merge` branches index `stats[kind.indexOf(...)]` (−1 → `undefined`). Those strategies do not exist in the data (M1 §3). | `pseudo/utils.ts:33-43`, `58-61` | change: return `Option`; drop the two strategies |
| PS8 | `isWaystoneBonus` calls `filter.tradeId.some(...)`; in EE2's flow `tradeId` is `undefined` for a stat with no id of its type (Kalandra filters those out first with `hasTradeIdOfType`, `create-stat-filters.ts:111`, `269`). In an EE2-based port this would throw. | K `waystone-modifiers.ts:21-23` | change: trade ids as `&[String]` (empty when none) |
| KS1 | `isBestRingAttribute` destructures `[source, ...others] = filter.sources` and reads `source.stat.stat.ref`; safe only because `isBestTier` (evaluated first) implies a non-empty list. | K `value-filters.ts:117-127` | change: `match filter.sources.as_slice() { [only] => … }` |
| KS2 | `bestTier` = `Math.min(...tiers)` with missing tiers as `Infinity`; when neither side has a tier (item copied without advanced descriptions), `Inf < Inf` is false and the attack damage is always the one left out. | K `mismatched-damage.ts:24-30`, `48` | carry (deterministic); note: tiers exist only with advanced copy (M0 copy key sends it) |
| KS3 | No input-size concerns: work is bounded by the item's stats (M1 S1 limits the text). | — | — |

### Efficiency

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| PE1 | Rule tables built at module load from `RESISTANCES_INFO.filter(...)` etc.; every rule scans every stat and source and does `rule.stats.find` by string. 16 rules × stats × sources: small. | `pseudo/index.ts:79-361`, `366-380` | change: static tables (`&'static [Rule]`), refs compared as `&str`; fine as is in cost |
| PE2 | After the rules, `statsByType.filter(m => !PSEUDO_RULES.some(r => r.stats.some(...)))`: rules × refs per stat. | `pseudo/index.ts:428-433` | change: a `HashSet<&str>` of consumed refs, built once (`LazyLock`) |
| PE3 | `ctx.filters.filter(f => !list.includes(f))` identity removals, O(n²). | `pseudo/index.ts:414-416`, `448-450`, `464-469`, `552` | change: build the pseudo filters in a local `Vec`, decide removals there, then append |
| PE4 | `calcPropBase` scans all stats per property with `Array.includes` on ref lists. | `calc-q20.ts:156-179` (called from `item-property.ts`, `maps.ts`) | carry: small n |
| PE5 | `maps.ts` calls `calcPropBounds(value, {flat:[], incr:[]})` nine times: with no refs it is the identity (`value=min=max=total`, no sources). | `pseudo/maps.ts:18-196` | change: build the roll directly |
| KE1 | `totalResistanceOfBase` re-runs the whole `filterPseudo` on the item to read two totals. | K `base-item-resistance.ts:26-34` | change: compute only the two totals (ele total, chaos total) with the same rule code |
| KE2 | `isMagicCraftingBase` / `isValuable` evaluated twice per check (`enableValuableFilters` and `enableBaseItemLevel`); `valuable.includes`, `leftOut.includes` O(n²). | K `value-filters.ts:171-191`, `216-221` | carry: trivial n; use indices or flags in Rust |

### Design and separation of concerns

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| PD1 | Hide reasons are i18n keys stored on the filter (`"filters.hide_ele_res"`, `"filters.hide_anointment"` …); two lack the `filters.` prefix (`"hide_attr_same_2nd_n_3rd"`, `"hide_attr_smallest_total"`), an upstream bug. | `pseudo/index.ts:88`, `130`, `445`, `474-477`; `item-property.ts:310`, `339`; `maps.ts:31`; `anointments.ts:62`; K `base-item-resistance.ts:52` | change: `enum HideReason` in `og-core`; the UI words it |
| PD2 | `propToFilter`/`noSourcePseudoToFilter` fabricate a fake `Stat`, fake modifier and fake source to reuse `calculatedStatToFilter`, then overwrite `sources`, `tag`, `disabled`, `hidden`. | `item-property.ts:482-566` | change: a direct `property_filter(id, roll, decimals, sources)` that calls the shared roll-range helper; no fake stats (Rust `StatSource` indexes `item.modifiers`, so fake sources cannot exist anyway) |
| PD3 | `dp: 2 as unknown as boolean` smuggles "two decimals" through a boolean for crit; `calculatedStatToFilter` checks `dp === 2` behind `@ts-expect-error`. | `item-property.ts:380`; `create-stat-filters.ts` (filterDefault, Kalandra diff shows it) | change: `Decimals` enum (`None`, `Auto`, `Fixed(u8)`); crit uses `Fixed(2)` (Kalandra: `decimals` keyed on `item.crit`, `create-stat-filters.ts:447-448`) |
| PD4 | Elemental sub-filters keyed by magic indices `INTERNAL_TRADE_IDS[12..15]`, with a "DO NOT ADD OR REMOVE" comment guarding the order. | `item-property.ts:272-288`, `319`; `interfaces.ts:158-190` | change: `enum InternalTradeId` and `enum Element`; `additional_info.elemental: [Option<FilterRoll>; 4]` or a small map |
| PD5 | Context object `FiltersCreationContext` is mutated by every step (`ctx.statsByType = …`, `ctx.filters = …`); steps depend on call order to "consume" stats. | `pseudo/index.ts:428-433`; `item-property.ts:446-448` | carry the consume-order semantics; change shape: each step takes `&mut Vec<StatFilter>` and returns the refs it consumed |
| PD6 | `talismanTier` read (PoE 1). | `anointments.ts:57-58` | drop |
| PD7 | Ring anointments from `stat.anointments` (PoE 1 blight rings); no record in the synced data has `anointments` (0 of 3,109). | `anointments.ts:32-41`; `src/assets/data/interfaces.ts:43` | drop |
| PD8 | Kalandra gates smart defaults on "suggested price enabled" (`valuableSelected: suggestedPriceEnabled()`), coupling filters to the estimate feature. | K `../preset-options.ts:23` | change: config key "smart defaults" (owner Q8) passed in `FilterOptions` |
| PD9 | `defaultAllSelected` option threaded through stat filters; not in the config list (Q8). | `create-stat-filters.ts:43`, `243-245` | change: fixed to `false` → the branch is dead; drop the option (confirm, see Q-list) |
| KD1 | Value filters mutate the caller's arrays in place (`filter.disabled = false`, `filters.push(magicRarityFilter())`, `filters.itemLevel.disabled = false`). | K `value-filters.ts:174`, `181`, `190`, `198`, `203`, `221` | carry: `&mut [StatFilter]` / `&mut ItemFilters` is the Rust equivalent |
| KD2 | `totalResistanceOfBase` builds a full `FiltersCreationContext` and calls back into `filterPseudo`. | K `base-item-resistance.ts:26-32` | change (KE1) |
| KD3 | Kalandra API differences: `STAT_BY_REF(ref, type)`, `ITEM_BY_REF`, `hasTradeIdOfType`, `SEARCHED_AS_EXPLICIT`, `FILTER_TAG_BY_MODIFIER_TYPE`, `ELEMENTAL_TRADE_IDS`. | K `pseudo/index.ts:250`; `modifiers.ts:222-233` | change: rewrite against the Rust data/filter API (port-scope "Hook points") |

### Simplicity

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| PP1 | 163 lines of commented-out pseudo rules (spirit, attack/cast speed, crit, damage, regen, leech, mana regen). 26 of their refs do not exist in the data any more. | `pseudo/index.ts:184-347` | drop |
| PP2 | Dead exports: `refEffectsPseudos`, `translatedEffectsPseudos`, `PSEUDO_REF_SET` (no caller in `src/`; item-editor leftovers); `metaNotFilter` (no caller); `__testExports`. | `pseudo/index.ts:598-633`; `pseudo/utils.ts:86-97` | drop |
| PP3 | Rule fields used by no live rule: `replaces` (only in commented rules) and its removal code; `group: "to_all_res"` has one member. | `pseudo/index.ts:70`, `412-417`, `83`, `484-489` | drop `replaces`; express the three groups (`to_x_ele_res`, `to_x_attr` + `to_all_attrs`, the all-res helper) as named post-steps |
| PP4 | `isSingleAttrArmour` always returns `true` (`… \|\| true`), so AR/EV/ES are always enabled. Kalandra replaced it with `disabled: false`. | `item-property.ts:75`, `96`, `117`, `450-460` | change: `disabled: false`, drop the function |
| PP5 | `filterBasePercentile` (PoE 1, Emperor's Vigilance). | `item-property.ts:33-48` | drop (scope) |
| PP6 | `mapGold` branch: the parser never sets it (no client string); `ref` comments "doesn't exist in 0.5.2" on magic/rare monsters. Rust `WaystoneProps` has no gold. | `maps.ts:140-155`, `59`, `80` | drop gold; carry magic/rare monsters (older waystones print them; Kalandra comment) |
| PP7 | Unique waystones excluded by a guard inside `mapProps`; callers already route by category. | `maps.ts:14-15` | carry the guard (Kalandra's copy lost it; EE2 is the reference, Q6) |
| PP8 | `"Spirit: #%"` label on a flat value. | `item-property.ts:424` | change: `"Spirit: #"` (label only; query uses `item.spirit`) |
| PP9 | `isPdpsImportant` lists categories by EE2 enum names (`OneHandedAxe`, …, `Trap`). | `item-property.ts:462-480` | carry, mapped to Rust `ItemCategory` (`OneHandAxe`, `Trap`, `Warstaff`, …) |
| PP10 | Missing-fractured copies are shallow (`{...f, tag}`): copies share `roll`/`sources` objects with the explicit filters, and keep the **explicit** trade ids (`tradeId` is not changed), so the query searches `explicit.stat_*` under a "fractured" tag. | `missing-fractured-rules.ts:6-10` | carry the behaviour (clone in Rust); see Q4 |
| PP11 | EE2 test cases 1-3 of `missing-fracture-rules.test.ts` assert nothing: `expect(x).toEqual(JSON.parse(JSON.stringify(x)))`. Case 1 also passes the same array twice, so the rule doubles it. | `specs/.../missing-fracture-rules.test.ts:19`, `46`, `72` | change: real assertions (Kalandra's rewrite has them) |
| PP12 | Waystone revives: `hidden` and `disabled`; pack size etc. `disabled` only. Monster Rarity and Monster Effectiveness reuse the ids of Rare/Magic Monsters, so an item printing both old and new lines yields two filters with the same id. | `maps.ts:17-36`, `157-197` | carry; query builder must define which wins (note for query design) |
| PP13 | `EMOTIONS` table duplicates item names; all 13 exist in `items.ndjson` (`refName`). | `anointments.ts:5-19` | carry as a constant; data test that each name is an item |
| PP14 | Tablet "uses remaining" rule lists 7 refs; the data has 8 (`Adds Vaal Beacons to a Map \n# use remaining` missing). Kalandra adds it and tests that every `\n# use remaining` stat is covered. | `pseudo/index.ts:348-360`; K `pseudo/index.ts:216` | change: include it (see Q3) |
| KP1 | `isWaystoneBonus` is one set lookup; `manyModifiersFilter` duplicates EE2's 8-mod filter. | K `waystone-modifiers.ts:7-50` | carry `BONUS_IDS`/`isWaystoneBonus`; drop `manyModifiersFilter` (scope) |
| KP2 | `magicRarityFilter()` is the same object as EE2's low-ilvl filter minus `disabled/hidden`. | K `value-filters.ts:149-158`; EE2 `create-stat-filters.ts:785-793` | change: one constructor with `disabled`/`hidden` args |
| KP3 | Long doc comment on `enableValuableFilters` is the spec of the rules; keep it as a short list in Rust. | K `value-filters.ts:160-166` | carry (as brief comments) |

### Scope

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| PC1 | Atzoatl and Mirrored Tablet rules: every rule commented out; neither base in the data. Confirmed dropped. | `pseudo/atzoatl-rules.ts`, `reflection-rules.ts`; callers `create-stat-filters.ts:142-149` | drop |
| PC2 | `utils.ts` is needed only for EE2's crossbow not-cannon rule (`applyCrossbowRules` → `findAndResolveByRef` + `statToNotFilter`), which stays (Q7 "EE2 handles cannons"). | `create-stat-filters.ts:862-871` | carry `find_and_resolve_by_ref`, `stat_to_not_filter`; drop the rest (PP2, PS7) |
| PC3 | `calc-q20.ts` (QUALITY_STATS, `propAt20Quality`, `calcPropBounds`, `calcPropBase`, `calcFlat`, `calcIncreased`) is not in Rust yet; `item-property.ts`/`maps.ts` need it. `calcPropPercentile` is base-percentile only. | `src/parser/calc-q20.ts` | carry with this area (plan M2 bullet); drop `calcPropPercentile` |
| PC4 | **Waystone bonus switch is unreachable in EE2's flow.** EE2 routes non-unique `Map` items to the exact-only preset (`create-presets.ts:46`); `mapProps` runs only in `createExactStatFilters` (`create-stat-filters.ts:114`). Kalandra calls `enableValuableFilters` (which holds `isWaystoneBonus`) only from `initUiModFilters` (K `create-stat-filters.ts:280`), and only reaches waystones because it also removed `Map` from the exact-only list (K `create-presets.ts:36-43`), moved `mapProps` into `filterItemProp` (K `pseudo/item-property.ts:33-35`) and dropped `Map` explicits from the exact keep list (K `create-stat-filters.ts:88`). | as listed | change: hook the bonus switch into the exact preset's `Map` branch (EE2 `create-stat-filters.ts:128-140`), gated by smart defaults and `rarity == Rare` (see Q1) |
| PC5 | Kalandra edits in the hook files beyond the scoped hooks (not listed in port-scope, so not ported unless the owner says so): `hasTradeIdOfType` filter on stat filters (`:111`, `:269`); rare items with ≥ 5 explicit mods lose explicit filters in exact presets except tablets/jewels (`:81-89`); `searchInRange` for relics no longer 0 and maps capped at 2 (`:47-50`); flask Enkindling exception dropped (`:192-198` area); crit decimals rule (`:447-448`); `option` guard (`:347`, `:357`); `create-item-filters.ts` changes (charm, quality, sockets, corrupted waystone, magic-rarity in exact). | K `create-stat-filters.ts`, `create-item-filters.ts` | drop (out of scope); list the ones the ported Kalandra tests depend on (see §5, Q2) |
| PC6 | Kalandra's own reload-speed fix: EE2's reload-time range ignores `#% increased Reload speed` (the stat exists in the data); Kalandra adds it to `OTHER_PSEUDO_STATS.RELOAD_SPEED` and tests it. | EE2 `item-property.ts:388-412`, `calc-q20.ts:80-83`; K `calc-q20.ts:80-85` | not in scope → Q5 |
| KC1 | Scoped Kalandra hooks: `createPresets` takes `valuableSelected`; `enableBaseItemLevel` on the pseudo preset; `totalResistanceOfBase` wraps the base-item preset's stats; `enableValuableFilters` after `finalFilterTweaks` and before `defaultAllSelected`; low-ilvl `Rarity: Magic` filter via `magicRarityFilter()`. | K `create-presets.ts:10-11`, `30`, `66-68`, `77-81`; `create-stat-filters.ts:205`, `280`, `689-694` | carry, rewritten against the EE2 port |
| KC2 | `not-cannon.ts` calls in the hooks (`:197`, `:289`). | K `create-stat-filters.ts` | drop (Q7) |
| KC3 | `totalResistanceOfBase` is applied whether or not smart defaults are on (not gated by `valuableSelected`). | K `create-presets.ts:77-81` | carry (upstream behaviour); confirm in Q6 |

### Hard-coded stat refs (each needs a data test that it exists, with the trade-id type it is used with)

All checked against `data/stats.ndjson` (this repo). Every **live** ref exists; the 26 missing refs are all in the
commented-out rules (PP1).

| Group | Where | Refs | In data |
| --- | --- | --- | --- |
| Resistances (sources) | `pseudo/index.ts:12-54` | `#% to All Resistances` (sanctum ids only), `#% to all Elemental Resistances`, `#% to {Fire,Cold,Lightning,Chaos} Resistance`, `#% to Fire and Lightning Resistances`, `#% to Fire and Cold Resistances`, `#% to Cold and Lightning Resistances`, `#% to {Fire,Cold,Lightning} and Chaos Resistances` (12) | all |
| Attributes (sources) | `pseudo/index.ts:56-64` | `# to all Attributes` (group), `# to {Strength,Dexterity,Intelligence}`, `# to Strength and Intelligence`, `# to Strength and Dexterity`, `# to Dexterity and Intelligence` (7) | all |
| Pseudo outputs (need `pseudo` trade id) | `pseudo/index.ts:81-349` | `#% total to all Elemental Resistances`, `#% total Elemental Resistance`, `#% total to {Fire,Cold,Lightning,Chaos} Resistance`, `+# total to all Attributes`, `+# total to {Strength,Dexterity,Intelligence}`, `+# total maximum Life`, `+# total maximum Mana`, `#% total increased maximum Energy Shield`, `+# total maximum Energy Shield`, `#% increased Movement Speed` (pseudo id inside a trivial-merge group), `# uses remaining` (16) | all, with `pseudo` ids |
| Other sources | `pseudo/index.ts:169-358` | `# to maximum Life`, `# to maximum Mana`, `#% increased maximum Energy Shield` (group), `# to maximum Energy Shield` (group), `#% increased Movement Speed`, 7 × `… to a Map \n# use remaining` (Irradiated, Ritual Altars, Kalguuran Expedition, Mirror of Delirium, Otherworldy Breach, Map Boss, Abysses); data also has Vaal Beacons (PP14) | all |
| Item-property | `item-property.ts:50-60`, `173-184`, `127`, `191`, `208-238`, `367-368`, `392`, `417` | `#% increased Block chance`, `#% increased Attack Speed`, `#% to Critical Hit Chance`, `#% increased Critical Hit Chance`, `Adds # to # {Fire,Cold,Lightning} Damage`, `#% increased Spirit`; plus `QUALITY_STATS` refs | all |
| `QUALITY_STATS` / `OTHER_PSEUDO_STATS` | `calc-q20.ts:14-91` | `# to Armour`, `#% increased Armour`, `#% increased Armour and Energy Shield`, `#% increased Armour and Evasion`, `#% increased Armour, Evasion and Energy Shield`, `# to Evasion Rating`, `#% increased Evasion Rating`, `#% increased Evasion and Energy Shield`, `# to maximum Energy Shield`, `#% increased Energy Shield`, `Adds # to # Physical Damage`, `#% increased Physical Damage`, `# to maximum Runic Ward`, `#% increased Runic Ward`, `# to Spirit` (31 incl. repeats) | all |
| Waystone | `maps.ts:9` | `# Modifiers` (pseudo `pseudo.pseudo_number_of_affix_mods`; matcher string has a trailing space) | yes |
| Anointment | data | `Allocates #` (960 matchers with `oils`, indices 0-12) | yes |
| Cannon (utils caller) | `create-stat-filters.ts:863` | `Cannot load or fire Ammunition` (implicit) | (other area; check there) |
| Value filters | K `value-filters.ts:20-75` | `#% increased Rarity of Items found`; `# to {Strength,Dexterity,Intelligence}`; 16 × `# to Level of all … Skills`; `#% increased Critical Damage Bonus`, `#% to Critical Damage Bonus`, `#% increased Critical Damage Bonus for Attack Damage`, `#% increased Critical Spell Damage Bonus`, `#% increased Critical Hit Chance`, `#% to Critical Hit Chance`, `#% increased Critical Hit Chance for {Attacks,Spells}`, `#% increased {Spell,Elemental,Fire,Cold,Lightning,Chaos} Damage`, `#% increased Elemental Damage with Attacks`, `Gain #% of Damage as Extra {Fire,Cold,Lightning,Chaos,Physical} Damage`, `Adds # to # Physical Damage to Attacks`, `Adds # to # {Fire,Cold,Lightning} damage to Attacks` (lower-case "damage" in the data), `Adds # to # Chaos Damage to Attacks`, `#% increased Attack Speed`, `#% increased Cast Speed`, `# to Spirit`, `#% of Armour also applies to Elemental Damage` (49) | all |
| Jewel stats | K `jewel-stats.ts:5-36` | 30 refs (`#% increased Attack Damage` … `Minions have #% increased Critical Hit Chance`) | all |
| Mismatched damage | K `mismatched-damage.ts:6-22` | 5 × added-to-attacks, `#% increased {Fire,Cold,Lightning,Chaos,Spell} Damage`, `#% increased Cast Speed` (11) | all |
| Base resistance | K `base-item-resistance.ts:7-8` | `#% total Elemental Resistance`, `#% total to Chaos Resistance` | yes |
| Synthetic refs (not data) | `item-property.ts`, `maps.ts`, K `value-filters.ts:151-153` | `Armour: #`, `Evasion Rating: #`, `Energy Shield: #`, `Block: #%`, `Runic Ward: #`, `Total DPS: #`, `Elemental DPS: #`, `Physical DPS: #`, `Attacks per Second: #`, `Critical Hit Chance: #%`, `Reload Time: #`, `Spirit: #%`, `Revives Available: #`, `Monster Pack Size: #`, `Magic Monsters: #`, `Rare Monsters: #`, `Waystone Drop Chance: #%`, `Map Item Rarity: #%`, `Monster Rarity: #%`, `Monster Effectiveness: #%`, `Rarity: Magic`, `# Empty Modifier` | n/a: become `InternalTradeId` variants with labels |

Internal trade ids used here: `item.{armour,evasion_rating,energy_shield,block,runic_ward,total_dps,physical_dps,
elemental_dps,crit,aps,reload_time,spirit,has_elemental_affix,has_elemental_{fire,cold,lightning}_affix,rarity_magic,
map_revives,map_pack_size,map_magic_monsters,map_rare_monsters,map_drop_chance,map_item_rarity}`;
`BONUS_IDS` = `map_pack_size, map_magic_monsters, map_rare_monsters, map_drop_chance, map_item_rarity` (not revives).

## 3. Feature inventory

| Feature | Upstream | Proposal | Note |
| --- | --- | --- | --- |
| Pseudo totals: resistances (total ele, per element, chaos), attributes, life (+2/str), mana (+2/int), ES, ES%, movement speed, tablet uses | EE2 `pseudo/index.ts:79-361` | port | with Vaal Beacons line (Q3) |
| Per-rule defaults: disabled unless `disabled:false`; chaos res hidden when only from a rune, else enabled; movement speed enabled unless a single implicit source | `pseudo/index.ts:124-135`, `215-223` | port | `Augment`/`AddedAugment` → `ModifierType::Rune` only |
| `required` sources (life, mana need their base stat) | `pseudo/index.ts:383-392` | port | |
| Consume source stats (removed from per-stat filters) | `pseudo/index.ts:428-433` | port | |
| Keep only the highest single-element total (tie → none), hidden `hide_ele_res` | `pseudo/index.ts:435-451` | port | |
| Attribute pruning (3 equal + to-all → drop singles; else drop to-all; hide smallest when < 30%) | `pseudo/index.ts:453-482` | port | |
| "Total to all elemental res" helper (all + weakest element), always disabled+hidden; removed when 0 | `pseudo/index.ts:79-90`, `484-580` | port | |
| Commented rules; `replaces`; `refEffectsPseudos` & co. | `pseudo/index.ts` | drop | PP1-PP3 |
| Armour props: AR/EV/ES at q20 (enabled), block, runic ward (disabled) | `item-property.ts:62-171` | port | |
| Weapon props: total/phys/ele DPS at q20, per-element info, APS, crit (2 decimals), reload (inverted), spirit | `item-property.ts:186-444` | port | eDPS disabled+hidden < 15 %; pDPS disabled unless pDPS-heavy category and ≥ 67 % |
| Consume property stats (`ARMOUR_STATS`, `WEAPON_STATS`) | `item-property.ts:446-448` | port | |
| Base percentile | `item-property.ts:33-48` | drop | scope |
| Reload speed in reload range | K `calc-q20.ts` | **open (Q5)** | |
| Waystone props: revives (hidden), pack size, magic/rare monsters, drop chance, item rarity, monster rarity, effectiveness (all disabled) | EE2 `maps.ts` | port | gold dropped |
| 8-mod filter `# Modifiers ≥ n` (explicit+fractured count ≥ 8, enabled, range 0) | EE2 `maps.ts:199-216` | port | Kalandra's duplicate dropped |
| Waystone bonus switch (`BONUS_IDS`) | K `waystone-modifiers.ts:11-23` | port | hook point **open (Q1)** |
| Anointment oils decode (amulet enchant) + hide/disable unless a high-value oil, when modifiable | EE2 `anointments.ts` | port | ring anoints, talisman dropped |
| Missing-fractured rule (copy explicits as fractured when none marked) | EE2 `missing-fractured-rules.ts` | port | trade ids: **Q4** |
| `findAndResolveByRef`, `statToNotFilter` | EE2 `pseudo/utils.ts` | port | for EE2's cannon rule only |
| `metaNotFilter`, `percent-merge`/`flag-merge` hints | EE2 `pseudo/utils.ts` | drop | dead |
| Valuable stats of rares and magic crafting bases (+ jewel list for jewels) | K `value-filters.ts`, `jewel-stats.ts` | port | gated by smart defaults |
| Magic jewel: all shown explicits on | K `value-filters.ts:172-177` | port | |
| Magic crafting base: `Rarity: Magic` filter on; item level on when no valuable stat | K `value-filters.ts:136-158`, `211-222` | port | `maxUsefulItemLevel − 3` boundary |
| Implicit item rarity on with an explicit rarity (rares) | K `value-filters.ts:92-103` | port | |
| Fallback: nothing on (or only the granted skill) → best-tier filters on | K `value-filters.ts:193-200` | port | |
| Rare ring: single tier-1 attribute total on | K `value-filters.ts:113-127`, `201-204` | port | |
| Veiled (unrevealed) rare: untouched | K `value-filters.ts:178` | port | `item.unrevealed` |
| Mismatched damage | K `mismatched-damage.ts` | port | |
| Total ele res replaces single-element explicit on magic base-item preset | K `base-item-resistance.ts` | port | |
| `manyModifiersFilter`, `not-cannon.ts`, Kalandra map flow | K | drop | scope |
| Other Kalandra hook-file edits (PC5) | K | drop unless owner says | **Q2** |

## 4. Interfaces needed

### From data (`og_core::data`)

- `Stat` gains `better: StatBetter` (−1/0/1 in data, read as enum), `trade.option: bool`, `trade.inverted: bool`
  (M1 §3 deferred these to M2). `StatMatcher` gains `oils: Option<String>` (M1 §3).
- `GameData::pseudo_stat(ref) -> Option<&Stat>`: the stat with that ref and a `pseudo` id, also inside a group
  (`#% increased Movement Speed` is in a trivial-merge group).
- `GameData::stat_entry_by_ref` + a resolver by context (category, mod type) for `find_and_resolve_by_ref`
  (EE2 `_resolveTranslation` with empty match string); must not mutate shared data (M1 E3, `Cow`).
- `GameData::items_by_ref(Item, name)` for the emotion data test (optional at runtime).
- Startup check (test, not runtime): every hard-coded ref above exists with the needed trade-id type.

### From the item model (`og_core::item`)

| Upstream field | Rust | Status |
| --- | --- | --- |
| `category`, `rarity`, `itemLevel`, `quality`, `qualityType`, `info.refName`, `info.craftable` | `category`, `rarity`, `item_level`, `quality`, `quality_type`, `base.ref_name`, `base.craftable` | present |
| `armourAR/EV/ES/BLOCK/RW` | `armour.{armour,evasion,energy_shield,block,ward}` | present |
| `weaponPHYSICAL/ELEMENTAL/FIRE/COLD/LIGHTNING/CRIT/AS/RELOAD/SPIRIT` | `weapon.{physical,elemental,fire,cold,lightning,crit,aps,reload,spirit}` | present |
| `mapRevives/PackSize/MagicMonsters/RareMonsters/DropChance/ItemRarity/MonsterRarity/Effectiveness` | `waystone.{revives,pack_size,magic_monsters,rare_monsters,drop_chance,item_rarity,monster_rarity,effectiveness}` | present |
| `mapGold` | — | absent (dead upstream; drop) |
| `newMods[].info.{type,tier,generation,name}` | `modifiers[].info.{mod_type,tier,generation,name}` | present |
| `statsByType[]` (`stat`, `type`, `sources[]{modifier, stat, contributes}`) | `stats[]` (`StatSum`), `StatSource{modifier: usize, stat: usize, contributes}` | present; sources are indices → need `Item::source_stat(&StatSource) -> &ParsedStat` and `Item::source_modifier(&StatSource) -> &Modifier` |
| `isVeiled` | `unrevealed` | present (rename) |
| `isFractured`, `isCorrupted`, `isUnmodifiable`, `itemIsModifiable()` | `fractured`, `corrupted`, `unmodifiable`, `is_modifiable()` | present |
| `talismanTier`, `basePercentile`, `influences`, `isSynthesised`, `mapBlighted` | — | absent; PoE 1 (drop) |
| `augmentSockets` (`getMaxSockets` gates `filterPseudo` on uniques) | `rune_sockets.normal` | present |

### From the parser/M2 calc port

- `stat_sources_total(sources) -> Option<StatRoll>` and `translate_stat_with_roll` (`parser/modifiers.ts`; plan M2).
- `calc-q20`: `QUALITY_STATS`, `prop_at_20_quality`, `calc_prop_bounds(total, refs, item, inverted)`,
  `calc_prop_base`, `calc_flat`, `calc_increased`.

### From the filter core (same M2 module set, other areas)

- `StatFilter { trade_ids, stat_ref, text, tag: FilterTag, oils, sources, roll: Option<FilterRoll>, option, hidden:
  Option<HideReason>, disabled, additional_info }`; `FilterRoll { value, min, max, default, bounds, decimals, negated,
  trade_invert }`.
- `calculated_stat_to_filter(sum, search_in_range, item)` (range rules, `better`, decimals), `short_roll_to_filter`,
  `percent_roll`, `percent_roll_delta`, `round_roll`.
- `common`: `max_useful_item_level(category)`, `explicit_modifier_count(item)`, `has_crafting_value`,
  `likely_finished_item`.
- Presets: exact / base-item / pseudo builders with hook points for (a) `enable_valuable_filters` after
  `final_filter_tweaks`, (b) `enable_base_item_level(&mut ItemFilters, &[StatFilter], item)`, (c)
  `total_resistance_of_base(Vec<StatFilter>, item, range) -> Vec<StatFilter>` on the base-item preset, (d) waystone
  bonus switch in the exact `Map` branch (Q1).
- `ItemFilters.item_level: Option<FilterNumeric>` (EE2 sets it for magic/rare non-map items, disabled when not exact).
- `FilterOptions { search_stat_range: u32, smart_defaults: bool }` (Q8 config keys); no `defaultAllSelected` (PD9).

### From query building

- `InternalTradeId` enum (`item.*` ids above) mapped to `equipment_filters` / `map_filters` / `type_filters` keys
  (`ar`, `dps`, `edps`, `pdps`, `aps`, `crit`, `reload_time` as **max**, `spirit`, `map_revives`, `map_packsize`,
  `map_magic_monsters`, `map_rare_monsters`, `map_bonus` (= drop chance), `map_iir`, `rarity` = `magic`).
- Elemental option on `item.elemental_dps` → "not" group with the other elements' explicit ids.
- Defined behaviour for two filters with the same internal id (PP12).
- `pseudo.pseudo_number_of_affix_mods` sent as `{min}`.

## 5. Upstream tests

### EE2 (MIT) — in scope

| Spec | describe → it | Cases | In scope | Notes |
| --- | --- | --- | --- | --- |
| `pseudo/index.test.ts` (318) | `filterPseudoSources`: "should do nothing if no stats", "should do nothing if no stats have any sources", "should add all, for each source if all return true", "should filter based on mapFn" | 4 | drop as written | test a private helper via mocks and `as unknown` casts; in Rust it is a `flat_map`; covered by the `filterPseudo` cases; record in provenance |
| | `filterPseudo`: "should do nothing if no stats by type", "should add pseudo for stat", "should add 2 different pseudos", "should merge two of same stats", "should join related stats", "should only keep highest ele res", "should add tablet implicits" | 7 | yes | stats built by hand (`createStatHelper`: one source, value 25 by default) → needs a Rust test builder that makes an `Item` with modifiers + `StatSum`s |
| `pseudo/item-property.test.ts` (119) | `Weapon prop tests`: "should do nothing if no weapon stats", "should do add props if it has them" (5 filters: pDPS 120 at q20, APS 1, crit 4, reload 100, spirit 100), "should keep 2 sig figs of crit" (15.95), "should keep dp on attack speed" (1.35) | 4 | yes | category `FishingRod` (PoE 1, in EE2's `WEAPON` set) → retarget to a PoE 2 weapon (e.g. `Crossbow`, `Bow`) |
| `missing-fracture-rules.test.ts` (121) | `applyMissingFracturedRules`: "Should do nothing if item is not fractured", "Should do nothing if fractured and a modifier is fractured", "Should do nothing if fractured and item has some fractured mod and non fractured mods", "Should append explicit stats, as fractured mods to filters" | 4 | yes | cases 1-3 tautological (PP11): port with real assertions (lengths, tags); case 1's "not fractured" check is the caller's, so test it at the caller |
| `maps.ts`, `anointments.ts`, `utils.ts` | — | 0 | — | no upstream tests; see Kalandra tests below |

### Kalandra (AGPL) — in scope by port-scope

| Spec | describe → it | Cases | In scope | Notes |
| --- | --- | --- | --- | --- |
| `value-filters.test.ts` (463) | `enableValuableFilters`: "turns on the valuable stats of a rare and no other"; "turns on a valuable stat at any tier, and a stat that is not valuable at none"; "searches a magic crafting base among magic items, with its valuable stats"; "searches the suffix that makes a magic armour valuable, and not its implicit with the same text"; "searches a magic crafting base without a valuable stat from its item level up"; "takes a magic item as a crafting base from 3 levels below the highest useful item level"; "leaves a magic item that cannot be crafted on as it is"; "searches a magic jewel by all its modifiers, also those that are not valuable on other items"; "searches a corrupted magic jewel by its modifiers too"; "searches a rare jewel by its damage and speed, and not by its other modifiers"; "counts the damage of a jewel as valuable on no other item"; "searches a rare waystone by its bonuses, and not by its revives or modifiers"; "leaves the bonuses of a waystone off without the estimated value, and of a magic waystone"; "searches a rare wand by the damage it gains, and not by its other modifiers"; it.each ×3 "searches a rare with Chaos Damage of tier $chaosTier and attack damage of tier $physicalTier by the better one"; it.each ×2 "keeps the attack damage beside %s of the same type"; "keeps only the better one of Cast Speed and attack damage"; "searches a rare without a valuable stat by its modifiers of the best tier"; "does the same when the only filter on is the skill that the base grants"; "adds no rarity filter to a magic jewel, whose item level does not matter"; "leaves the stats of a veiled rare off"; "leaves a hidden filter off, such as the fractured copy of a valuable stat" | 22 `it` blocks, 25 cases | yes | |
| | ↳ `an attribute of a ring`: "is searched when one modifier of tier 1 gives it"; it.each ×5 "stays off %s" (worse tier, two modifiers, all attributes, amulet, magic ring); "does not keep a ring's other modifiers of the best tier off" | 3 blocks, 7 cases | yes | |
| | ↳ `the item rarity of the base`: "is searched with the rarity that a modifier of a rare adds"; "stays off when no modifier adds to it, and on a magic item" | 2 | yes | |
| | **Total** | **27 blocks, 34 cases** | | 13 fixtures: 11 Kalandra-only (`HypnoticKnuckle`, `MagicEmerald`, `MagicGoldRing`, `MagicJewel`, `MagicWarlordCuirass`, `Map8ModDropChance`, `RareEmerald`, `RareGoldAmulet`, `RareGoldRing`, `RareRubyRing`, `RareWand`) + `RareMap`, `WandRareItem` (already in Rust). Runs `createPresets` → `createTradeRequest`; asserts filter order, `disabled`, `hidden`, tags and query `rarity`/`ilvl`/`map_filters`. Waystone case expects `# Modifiers` first (Kalandra prepends it); EE2's 8-mod filter comes after the props → retarget order. Waystone cases need Q1. Expected values may depend on PC5 edits (e.g. `hasTradeIdOfType`, armour/implicit case "not its implicit with the same text") → see Q2 |
| `base-item-resistance.test.ts` (130) | `the resistance of a magic item in the Base item tab`: "is the total of every element, and the single one is hidden"; "is searched by its total alone when its tier turns it on"; "adds the resistance of the base, which the trade site counts too"; "keeps the filter of a modifier with chaos resistance"; "stays a single one on a rare item" | 5 | yes | inline item texts; asserts rows (ref, tag, min, on, hidden) of the `filters.preset_base_item` preset and two query stat ids (`explicit.stat_4015621042`, `explicit.stat_4220027924`, `pseudo.pseudo_total_elemental_resistance`). Range: `min(2, searchStatRange)` |
| `waystone-modifiers.test.ts` (38) | `the modifier count filter of a waystone`: "searches for at least eight modifiers when the waystone has eight" (`Map8Mod` → `{min: 8}`, enabled); "is left out for fewer modifiers" (`RareMap`) | 2 | retarget | to EE2's `maps.ts` 8-mod filter (scope); fixtures exist in Rust |

### Kalandra — noted only

| Spec | describe → it | Cases | Filter behaviour asserted |
| --- | --- | --- | --- |
| `trade/pathofexile-trade.test.ts` (246) | `pathofexile-trade tooltip parsing` (4: affix tiers on tooltip mods, hybrid lines, many tiers to one mod, many mods from one tier); `parseFetchResult` (4 + it.each ×4: title, DPS order in name block, defence from listing, corrupted tag; tags for twice corrupted / unidentified tier / unid+corrupted / mirrored+sanctified); `requestResults with a listing it cannot read` (1) | 14 | none: listing parsing and tooltip (deferred per port-scope); belongs to the trade-client review |
| `trade/property-filters.test.ts` (190) | `the item property filters of a trade search`: armour of a body armour (`ar ≥ 2927`); crossbow damage/speed/crit/reload (`dps 500, edps 240, pdps 268, aps 1.87, crit 5, reload_time max 0.93`); spirit of a sceptre (`spirit ≥ 151`); waystone props (`map_revives 2, map_packsize 34, map_rare_monsters 28, map_bonus 75`; fake-all-props `map_iir 17`); Monster Rarity/Effectiveness → `map_rare_monsters 32`, `map_magic_monsters 45`; user max on armour; user max on each waystone prop (includes `mapGold = 40` → `map_gold`); turned-off props not sent; it.each ×3 elemental option → "not" group with the other two elements' explicit ids; no element named → only `implicit.stat_3663551379` (the cannon not-filter) | 10 blocks, 12 cases | item-property + maps output through the query. Port with query building; drop the `map_gold` sub-assertion (no gold); fixtures exist in Rust. Uses `presets[0]` (EE2: exact preset for waystones; same values) |
| `filters/pseudo/anointments.test.ts` (110) | `the anointment filter of an amulet`: names emotions and hides (Allocates Cooked → Suffering, Ire, Envy); high-value emotion searched (Allocates Void → Isolation, Ire, Disgust); corrupted amulet searched; enchant only, not explicit `Allocates`; oils by name in data; unknown oil → none | 6 | cases 1-4 hold with EE2's index format (checked: Cooked `8,0,4`, Void `9,0,5`) → worth porting (EE2 has none); cases 5-6 test Kalandra's name-list data format → drop. Fixture `NewExplicitTypeDefinitions` exists in Rust |
| `filters/pseudo/index.test.ts` (351) | EE2's 11 + "should add uses remaining for every tablet stat with a use count" (data-driven, catches Vaal Beacons) + "should give a Temple Tablet an enabled uses remaining filter" (value 17, min 17) | 13 | the two new cases fit PP14/Q3 |
| `filters/pseudo/item-property.test.ts` (120) | Reload Time ×2 (Kalandra reload-speed fix, PC6); crit ≥ 10 % keeps 2 decimals (15.95, default min 15.41); it.each ×4 defences start enabled | 7 | crit and defences match EE2 behaviour (PD3, PP4); reload depends on Q5 |
| `filters/missing-fracture-rules.test.ts` (66) | it.each (no-op cases) + "appends a fractured copy of each explicit stat" + "copies only the stats whose tag is explicit" | 3 blocks | fixes PP11; may replace EE2's cases |

## 6. Notes for the Rust design

- **Pipeline order matters** (upstream semantics to keep): `filter_item_props` (consumes property stats) →
  `filter_pseudo` (consumes pseudo source stats) → per-stat filters for what is left → `final_filter_tweaks`
  (anointment rules, hide reasons, low-ilvl `Rarity: Magic`) → `enable_valuable_filters` (smart defaults) → presets
  (`enable_base_item_level`, `total_resistance_of_base`). Exact preset: `map_props` first, tablet `filter_pseudo`,
  per-stat filters, `Map` branch hides non-property/pseudo/desecrated and returns (+ bonus switch, Q1).
- **Static rule tables**: `const RESISTANCES: [ResInfo; 12]`, `const ATTRIBUTES: [AttrInfo; 7]`,
  `PSEUDO_RULES: &[PseudoRule]` with `sources: &[(&str, multiplier)]`, `required`, `enabled_by_default`, and a
  `tweak: Option<fn(&mut StatFilter, &Item)>` for chaos res and movement speed. Derive the per-element lists in code
  (or as const arrays) instead of runtime `filter/map`.
- **Ref sets** (`VALUABLE_STATS`, `VALUABLE_JEWEL_STATS`, `ATTRIBUTES`, `BONUS_IDS`, consumed refs): `&[&str]` +
  `LazyLock<HashSet<&str>>` where looked up per filter; one `#[test]` iterates every table and asserts the ref exists
  in `GameData` with the expected trade-id type (pseudo outputs need `pseudo`).
- **Filters carry indices, not copies**: sources stay `StatSource` (indices into `item.modifiers`) with an adjusted
  `contributes` for multipliers; property filters may have empty sources. Value filters read
  `item.modifiers[src.modifier].info.tier`.
- **Enums instead of strings**: `HideReason`, `FilterTag`, `InternalTradeId`, `Element`, `Emotion` (13, ordered as
  the data's indices), `Decimals`.
- **Waystone props** need no `calc_prop_bounds`: roll = value, no sources.
- **Anointments**: decode once from `matcher.oils` (`"8,0,4"` → `[Emotion; 3]`); high-value set = Isolation,
  Ferocity, Contempt; hide+disable when modifiable and none is high-value. No ring/talisman paths.
- **Missing fractured**: clone the explicit filters with `tag = Fractured`; keep or swap trade ids per Q4.
- **Base resistance**: compute ele-total and chaos-total sums directly from `item.stats` with the pseudo rule
  definitions (shared code with `filter_pseudo`), range `min(2, search_stat_range)`; replaced explicit filters move to
  the end as hidden+disabled copies; total disabled iff all replaced were disabled.
- **Mismatched damage**: two small maps (`ADDED_TO_ATTACKS: ref → DamageType`, `NOT_FOR_ATTACKS: ref →
  Option<DamageType>`); best tier = min over sources, missing tier = `u32::MAX`.
- **Value filters entry**: `enable_valuable_filters(&mut Vec<StatFilter>, &Item)`; magic crafting base =
  `Magic && is_modifiable && max_useful_item_level != 1 && item_level >= cap − 3`; it pushes the enabled
  `Rarity: Magic` filter, mutually exclusive by item level with the hidden low-ilvl one from `final_filter_tweaks`
  (cap − 3 > ilvl). Keep that boundary in a test (79 → magic, 78 → nonunique for rings).
- **Provenance headers**: files with Kalandra logic start with
  `// Ported from Kalandra renderer/src/web/price-check/filters/<file> @ 32381f70 (AGPL-3.0).`; pseudo/property/maps/
  anointments from EE2 `@ a025aebe (MIT)`. Where Kalandra fixed EE2 code we adopt (guards, crit decimals), cite both.
- **Differences to record in architecture.md provenance**: hide reasons as enum (fixes the two unprefixed keys);
  Vaal Beacons tablet line (if Q3 yes); `isSingleAttrArmour` removed; `dp: 2` → `Decimals::Fixed(2)`; `Spirit: #`
  label; gold dropped; ring/talisman anoint paths dropped; bonus switch hook location (Q1); `filterPseudoSources`
  tests not ported; EE2's tautological fracture tests replaced.
- **Test support needed**: an `Item` builder for hand-made stat sums (EE2 `createStatHelper`, `makeCalcStat`,
  `createTestItem`), the 11 Kalandra fixtures, a `FilterOptions::test()` (range 10, smart defaults off), and a helper
  that runs presets → query for the Kalandra end-to-end cases.

## Open questions for the owner

| # | Question | Recommendation |
| --- | --- | --- |
| Q1 | Waystone bonus switch: in EE2's flow it is never reached (PC4). Hook it into the exact preset's `Map` branch (smart defaults on, rare, not unrevealed), or adopt Kalandra's waystone flow (Map via the pseudo preset — more Kalandra code, outside scope)? | Hook into EE2's exact `Map` branch; retarget the two waystone cases of `value-filters.test.ts` (order of `# Modifiers`) |
| Q2 | Some `value-filters.test.ts` expectations may rest on Kalandra edits outside scope (PC5: `hasTradeIdOfType`, ≥ 5-explicit rule, item-filter changes). Port the tests and decide each divergence at port time (adapt the expectation and record it), or port the specific edit a case needs? | Port tests; per divergent case, ask before porting the underlying edit |
| Q3 | Add `Adds Vaal Beacons to a Map \n# use remaining` to the tablet "uses remaining" rule (in the data, missing from EE2; Kalandra adds it), with Kalandra's data-driven test? | Yes |
| Q4 | Missing-fractured copies keep explicit trade ids (PP10). Keep parity, or use the stat's `fractured` ids? | Keep parity (game bug it covers is fixed upstream; cheap) |
| Q5 | Reload-time range ignores `#% increased Reload speed` in EE2; Kalandra fixed it (`calc-q20.ts`, 2 tests). Port the fix (outside the listed scope)? | Yes, small and tested |
| Q6 | `totalResistanceOfBase` runs even with smart defaults off (Kalandra); keep ungated? | Keep ungated (it changes which filter is shown, not what is on) |
| Q7 | Drop the `defaultAllSelected` option (not a config key, Q8 → fixed `false`)? | Drop |
