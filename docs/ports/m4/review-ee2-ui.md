# M4 review before: EE2's price-check window

Inventory of EE2's price-check window as a user sees and uses it, for the M4 panel scope
([porting process](../../plan.md#porting-process), steps 1–3). The Vue views are not ported; the panel should do what
they do where it matters. No Rust code.

Paths are under `renderer/src/web/price-check/` of EE2 @ a025aebe (MIT) unless noted. Short names: PCW
`PriceCheckWindow.vue`, CI `CheckedItem.vue`, FB `filters/FiltersBlock.vue`, FM `filters/FilterModifier.vue`, TL
`trade/TradeListing.vue`, TI `trade/TradeItem.vue`, TB `trade/TradeBulk.vue`. Kalandra (K) paths are the same tree.

## 1. Files read

| File | Lines | File | Lines |
| --- | --- | --- | --- |
| PriceCheckWindow.vue | 452 | trade/TradeListing.vue | 348 |
| CheckedItem.vue | 364 | trade/TradeItem.vue (one listing row) | 254 |
| filters/FiltersBlock.vue | 515 | trade/trade-api.ts (search, fetch, grouping) | 132 |
| filters/FilterModifier.vue | 611 | trade/TradeBulk.vue | 299 |
| filters/FilterBtnNumeric.vue | 159 | trade/bulk-api.ts | 116 |
| filters/FilterBtnLogical.vue | 58 | trade/TradeLinks.vue | 67 |
| filters/FilterBtnDropdown.vue | 88 | trade/OnlineFilter.vue | 78 |
| filters/FilterModifierTiers.vue | 98 | trade/OnlineFilterCore.vue | 141 |
| filters/FilterModifierItemIsElemental.vue | 124 | trade/RateLimiterState.vue | 116 |
| filters/FilterModifierItemHasEmpty.vue | 79 | trade/artificial-slowdown.ts | 31 |
| filters/FilterModifierAnointment.vue | 69 | trade/common.ts (`preventQueueCreation`) | 172 |
| filters/FilterName.vue | 108 | trade/ExtractionValue.vue | 116 |
| filters/UnknownModifier.vue | 52 | trends/PriceTrend.vue | 307 |
| filters/SourceInfo.vue | 105 | stack-value/StackValue.vue | 78 |
| ../ui/StatRollSlider.vue | 217 | unidentified-resolver/UnidentifiedResolver.vue | 89 |
| BackgroundInfo.vue | 61 | fallback/ReloadTradeData.vue | 101 |
| settings-price-check.vue | 451 | K trade/SuggestedPrice.vue | 87 |
| K initial-search.ts | 19 | K trade/suggested-price.ts (`RELIABILITY_TEXT`, text) | ~160 |

Skimmed only: `trade/TooltipItem.vue` (426, hover tooltip of a listing), `related-items/RelatedItems.vue`,
`item-editor/*`, `price-prediction/*` (commented out in CI:4–5).

Ours: `crates/core/src/filters/model.rs`, `trade/check.rs`, `trade/api.rs`, `estimate.rs`, `prices.rs`,
`crates/app/src/config.rs`.

## 2. Layout, top to bottom

The window is 28.75rem wide, beside the game's stash or inventory panel: it opens on the side opposite the click
(PCW:1–19, 371–380). Outside the panel, on the game side: related items and the rate-limit button (PCW:110–126).

| # | Region | Shows | From | Where |
| --- | --- | --- | --- | --- |
| 1 | Title bar | League id (click: settings); divine price in exalts, popover with 0.1–0.9 div conversions; spinner while poe.ninja loads; close X | leagues, poe.ninja rate | PCW:20–55 |
| 2 | Background info | Update notice; "leagues loading"; leagues error with Retry / Browser | leagues | BackgroundInfo.vue:1–18 |
| 3 | Cursor circle | Where the item was clicked (setting `showCursor`) | event position | PCW:58–62 |
| 4 | Parse error (instead of 5–11) | Error name and help, "Reload fallback data", raw item text | parser | PCW:63–82 |
| 5 | Unidentified unique picker (instead of 6–11) | "Which one?" grid of uniques on that base, icon + name | data | UnidentifiedResolver.vue:1–24, CI:268–274 |
| 6 | Name row | One button: unique name, else base, else "Any <category>" (the relaxed search); corrupted toggle: Not corrupted / Corrupted / Twice corrupted | `searchExact`/`searchRelaxed`, `corrupted` | FilterName.vue:1–22, 47–68 |
| 7 | Reference price | poe.ninja price with item icon; "Base item" label for valuable bases; volume per hour; 7-day change with sparkline; click opens poe.ninja; "Getting price…" for 800 ms | price file | trends/PriceTrend.vue:1–110 |
| 8 | Item filter chips | Numeric chips (name + min [– max]): sockets, waystone tier, ascendancy points, area level, item level, required level, stock, rune sockets, gem level, quality, unidentified tier / unrevealed; logical chips: Magic/Normal rarity, discriminator, unidentified, foil, mirrored / not mirrored, sanctified / not, ultimatum hint; the "N of M, stats" chip that collapses the stat list | `ItemFilters` | FB:4–163 |
| 9 | Item editor button | Catalyst / augment icon, popover editor (rings, amulets, jewels, rune sockets) | item | FB:165–190 |
| 10 | Preset tabs | Only when more than one preset: Pseudo / Base item / Exact… | presets | FB:198–212 |
| 11 | Stat filter list | One row per visible filter (below); "No relevant stats were found"; unknown modifiers; "Unable to determine fractured stat" warning | `StatFilter[]` | FB:213–263 |
| 12 | List footer | "Collapse ^" button; "Hidden" toggle (shows only hidden filters); "Mods" toggle (show sources on hover) | | FB:264–283 |
| 13 | Results, or Search row | Listings table (TL) or bulk table (TB); before a search: "Search" button and "Trade" link | | CI:16–38 |
| 14 | Stack value | "You have ×N → price", "Stack ×M → price" for stackables | price file | StackValue.vue:1–20 |
| 15 | Footer | Every 13th check a poe.ninja thanks box, else sometimes a tip; item-check links (wiki, poedb…) | | CI:40–66 |

Stat filter row (FM:1–144):

- Checkbox + modifier text with the roll in it; truncated, full text on hover (FM:10–35). Timeless jewel and "Grants
  skill" lines shortened (FM:343–363).
- Right side: augment icon if the item editor added it (FM:37–50); "Q20" note on armour/evasion/ES/DPS of
  modifiable items (FM:51–53, 216–228); min and max inputs, unless it is an anointment (FM:54–83).
- Second line: eye-slash icon for a hidden filter, popover with the reason (FM:88–106); tag (crafted, fractured,
  implicit, enchant, pseudo… with "x N" for several sources; not for properties, uniques' explicits)
  (FM:111–116, 195–207); tier badges T1/T2 (T3+ only with `alwaysShowTier`; for implicit-like tags "not tier 1")
  (FilterModifierTiers.vue:35–70); empty-affix choice (Any/Prefix/Suffix) (FilterModifierItemHasEmpty.vue); element
  choice for elemental DPS (Any/Fire/Cold/Lightning) (FilterModifierItemIsElemental.vue); roll slider, 12.5rem, only
  when the filter has bounds (FM:129–137).
- Anointment: the three oil icons and their summed poe.ninja price (FilterModifierAnointment.vue:1–64).
- "Mods" on: on hover, a panel under the row lists each source modifier (type, name, tier, rank) with its stat lines,
  non-contributing ones struck through, and each contribution (FM:3–7, 368–381; SourceInfo.vue).

## 3. Interactions

Filters:

- **Toggle a stat filter:** click the row's text or checkbox (FM:10–14, 283–289). Pressing Enter on it (click with
  `detail === 0`) submits the search instead.
- **Toggle a chip:** click its name (FilterBtnNumeric.vue:3, FilterBtnLogical.vue:37–42; read-only chips ignore it).
- **Edit min/max:** type in number inputs. Focusing an input turns the filter on, fills an empty field with the
  default and selects the text (FM:254–269; FilterBtnNumeric.vue:100–104). Right-click clears the field
  (FM:66, 271–281). The mouse wheel is swallowed (`@mousewheel.stop`), so scrolling never changes a value
  (FM:67, 81). Step 1, or 0.01 with decimals (FM:337). A chip whose min is left empty on blur goes back to 0 and turns
  off (FilterBtnNumeric.vue:105–110). No validation of min > max; the slider just draws nothing.
- **Drag the slider:** press and drag on the bar sets min (when only min is set) or max (only max), rounded to the
  stat's decimals; turns the filter on and focuses the matching input (StatRollSlider.vue:62–80, 93–128; FM:233–252).
  With both or neither set, the slider does nothing.
- **Elemental DPS:** click an element to search that element's DPS with its roll; right-click picks the element with
  min and max cleared ("only block other elements") (FilterModifierItemIsElemental.vue:36–56).
- **Empty slots:** click Any / Prefix / Suffix; sets min to that count (FilterModifierItemHasEmpty.vue:27–40).
- **Anointment:** nothing to choose; toggle only.
- **Name row:** click the name to switch exact name/base vs. relaxed category search; click the corruption label to
  flip corrupted / not corrupted (FilterName.vue:75–86). The `twice` state is display only.
- **Presets:** click a tab; the filters and stats shown switch to that preset's copy (FB:203–209, CI:136–148,
  354–356). Each preset keeps its own edits.
- **Collapse stats:** the "N of M, stats" chip or "Collapse" (FB:153–163, 266). "Hidden" shows only hidden filters,
  "Mods" shows sources; both reset on a new item (FB:354–360).
- `FilterBtnDropdown` is imported by FB but used nowhere in the template.

Search:

- **First search:** automatic only for uniques, heist blueprints, relics, charms, items without a trade category,
  unidentified and veiled items (CI:183–198). Everything else waits for the Search button (CI:29–34). Settings
  `smartInitialSearch` / `lockedInitialSearch` turn the automatic one off (CI:184–187). Kalandra searches every item
  with a rarity at once when its estimate is on (K initial-search.ts:5–18). Ours: every kind at once (M2 owner
  answer 10, decision 32).
- **Hover to search:** moving the mouse from the filters onto the Search button's area starts the search and blurs the
  focused input (CI:30, 276–288). Enter in the stat list also submits (FB:213, 262).
- **After a filter change:** results are discarded and the Search button comes back; no automatic re-search, no
  debounce (CI:235–249). Changes to the trade settings (listing type, league, currency, listed within) re-search at
  once (CI:251–266).
- **Rows appear after 900 ms** at the earliest, as 20 blank rows until then (TL:154–156, 233–244; TB:182, 217–224;
  artificial-slowdown.ts). Rationale upstream: the table does not jump.
- **More results:** no button and no pages. Two fetches of 10 in parallel, then more batches of 10 until there are 10
  grouped rows and 7 rows listed at most twice, up to 100 (trade-api.ts:74–125).
- **Listing type, league, currency, age:** "History" button left of the table (Instant / Online / Offline, the
  league when it is not the selected one; orange when a narrowing filter is on) opens radio groups: Instant or
  Online / Instant / Online / Any; listed within any…2 months; league; currency any / exalted / chaos / divine /
  exalted+divine (OnlineFilter.vue, OnlineFilterCore.vue). Bulk: in league / online / any.
- **"Likely price fixed" box:** when more than 15 rows and fewer than 5 priced in chaos/exalted/divine (or cheap
  aug/regal/transmute), a box offers "Filter by Exalt/Divine", which sets the currency filter and re-searches
  (TL:71–88, 248–250, 274–296).
- **Open on the trade site:** "Trade ↗" button: the search by id once searched, else the query in the URL
  (TL:199–203, CI:357–359, TradeLinks.vue). With the built-in browser on, a split button opens it inside the overlay
  (PCW:94–109, 414–427). Bulk opens the exchange for the shown currency; the error box's "Browser" uses
  `have: mirror` (TB:249–281).
- **Copy whisper:** none. EE2 has no whisper or copy in the price-check window.
- **Listing tooltip:** hold Shift over a row to see the listed item (setting `itemHoverTooltip`: off / keybind /
  always) (TI:166–210, TooltipItem.vue).
- **Bulk currency switch:** three buttons (exalt / chaos / divine) with their match counts; the one with more offers
  is picked; the other currencies are fetched on first view (TB:12–44, 226–247; bulk-api.ts:84–110).
- **Close:** title-bar X focuses the game (which hides the window), or hides it with the built-in browser
  (PCW:392–406). The window hides on focus loss (`hide-on-blur`, PCW:185). With the hold-key hotkey, moving the mouse
  out of the panel area closes it (`track-area`, PCW:266–291). No Escape handler in these views.
- **Keyboard otherwise:** Shift (tooltip), Enter (search), Tab between inputs. The hotkeys (`D` with Ctrl held, Ctrl+Alt+D
  locked) live in the main process.

## 4. States and messages

| State | What the user sees | Where |
| --- | --- | --- |
| Parsing failed | Red box "An error occurred while parsing the item", help, "Reload fallback data", raw text | PCW:63–82 |
| Unknown item | "Unknown Item: … likely supported in the next app update"; non-unique heist contracts and sentinels too | PCW:310–316 |
| Wrong game language | Error with both languages | PCW:319–327 |
| No league | Nothing below the title bar; leagues loading / failed box | PCW:89, BackgroundInfo |
| Unidentified unique | Picker of candidates, no filters | UnidentifiedResolver |
| Before search | Filters, Search button, Trade link | CI:29–38 |
| Searching | "Matched: …", 20 blank striped rows | TL:6, 233–244 |
| Partial | Rows fill in as each batch of 10 arrives; no "partial" label | trade-api.ts:74–125 |
| No results | "Matched: 0" and blank rows; no message | TL:7 |
| Rate limited | A search that would wait ≥ 1.5 s throws "Retry after N seconds" into the error box; no countdown, no auto retry. The "Rate limiting" button turns red while requests queue; it opens per-policy counters | trade/common.ts:150–172, RateLimiterState.vue |
| Trade error | "Error: <site message>" with Retry and Browser; "Query is too complex" adds a fix hint | TL:111–121, 251–259; TB:149–156 |
| Unknown modifiers | Orange-warning rows "Not recognized modifier", with "Reload fallback data" | UnknownModifier.vue, FB:228–235 |
| No stat filters | "No relevant stats were found" | FB:222–227 |
| Fractured, base preset, no fractured mod | "Unable to determine fractured stat" | FB:236–261, 455–468 |
| Hidden filter | Eye-slash, reason in a popover | FM:88–106 |
| Reference price loading | Spinner "Getting price from poe.ninja" (800 ms) | PriceTrend.vue:3–11 |

Kalandra estimate line (K trade/SuggestedPrice.vue:1–34), between the listing header and the table, not for
stackables (K TL:18–23), only when the setting is on and an exchange rate exists:

- `! Estimated value: ~ <price> (<low>–<high>) <high|medium|low> reliability`, coloured green / yellow / orange
  (K suggested-price.ts:21–28).
- `...` while listings load; "too few listings" when the estimator gives nothing.
- Hover: "Experimental"; "Where a quarter of {sellers} sellers ask as much or less. Older listings count more…
  Left out as likely price fixing: {leftOut}. These are asking prices, not sales."
- Amounts in the most valuable of div / chaos / exalt worth about one (K suggested-price.ts:130–160).

## 5. Table columns

Listings (TL:17–52, TI:8–98), 20 rows minimum:

| Column | Shown when | Content |
| --- | --- | --- |
| Price | always | `amount currency`, plus `(normalized abbrev)` in the core currency when listed in another, not divine; `× N` badge when grouped 3+ times, else `?` when the listing has no note |
| Stock | item has a stack size | stack size (summed when grouped) |
| Item level | item-level filter exists | ilvl (or the waystone's tier property) |
| Gem level | gems, uncut gems | level |
| Gem sockets | gems, items granting a skill | socket count |
| Quality | quality filter on, or gem | quality, blue |
| Listed | always | status dot (instant buyout / online / afk / offline), short relative age ("3 hr."), badges "You", "in demand", "Gone" |
| Seller | setting `showSeller` | account name or last character; "You" |

Grouping (trade-api.ts:23–49): same account and same price, or same account within the last two rows, merge;
stackables add stock, others count `listedTimes`.

Bulk (TB:53–146), 8 rows: price per item (4 decimals); `pays / items`; stock; fulfil count
(`floor(stock / items)`, warning icon when stock < one lot); listed (status dot, age, "You"); seller (setting).

## 6. Settings that change the window

Defaults in PCW:186–210; UI in settings-price-check.vue. M2 owner answer 3 (Q8) fixed several to upstream defaults
and removed their code (`defaultAllSelected`, `activateStockFilter`, previous-item currency, `useEn`,
`apiLatencySeconds`, `listed`). Our config keeps `league`, `smart_defaults`, `stat_range`, `collapse_by_account`.

| Knob | Default | Effect |
| --- | --- | --- |
| `leagueId`, custom league | – | League searched; title |
| `accountName` | – | "You" badge |
| `showSeller` | false | Seller column: no / account / last character |
| `searchStatRange` | 10 | ± % range filled in (ours: `stat_range`) |
| `coreCurrency` | exalted | Normalized price, bulk default currency |
| `activateStockFilter` | false | Stock chip on (fixed) |
| `currencyVolume` | both | Volume in the reference price |
| `requestPricePrediction` | false | poeprices (commented out) |
| `showCursor` | true | Cursor circle |
| `itemHoverTooltip` | keybind | Listing tooltip off / Shift / always |
| `showItemCheck` | true | Item-check links |
| `defaultAllSelected` | false | All stats on (fixed) |
| `alwaysShowTier` | false | T3+ badges |
| `builtinBrowser` | false | In-overlay browser |
| `collapseListings` | api | Send `collapse` (ours: `collapse_by_account`) |
| `smartInitialSearch`, `lockedInitialSearch` | true, true | Automatic first search |
| `apiLatencySeconds` | 2 | Extra delay (fixed) |
| `initialDelay` | 48 ms | Delay before copying |
| `defaultCurrency`, `listingType` | null, securable | Trade-setting defaults (ours: `securable` hard-coded in `trade/query.rs:132`) |
| `savedAugments` | {} | Item-editor presets |
| `showRateLimitState` | false | Rate-limit panel open |
| `tipsFrequency` (app) | – | Tips in the footer |
| K estimated value | off | Estimate line, and search at once |

## 7. Suggested M4 cut

Marked **[data]** where our Rust model lacks what the view needs.

Must-have for a week of play:

- **Name row** (name or base, relaxed toggle, corrupted toggle): the first thing checked; `Search`, `relaxed`, `corrupted`
  exist.
- **Item filter chips** with toggle and min/max typing: item level, quality, sockets etc. change prices a lot;
  `Numeric`/`Toggle`/`Flag` exist.
- **Stat filter rows**: checkbox, text with roll, min/max inputs, tag, T1/T2 badges: the core of rare pricing; tier comes
  from `ModifierInfo::tier` via `StatSource`.
- **Element and empty-slot choices**: small, and the model has `Extra::ElementalDps` / `Extra::EmptyModifier`.
- **Presets tabs**: the model has `Presets`; switching is just state.
- **Hidden filters** behind a "Hidden" toggle with the reason: otherwise hidden stats look like parser bugs;
  `HideReason` exists.
- **Unknown modifiers** listed with a warning: needed to capture fixtures; `Item::unknown_modifiers` exists.
- **Listings table**: price, ×N, stock, item level, age, online/instant dot; `Row`, `Listing` have these.
- **Bulk table** for currency: price per item, stock, age; `Offer` has it. Currency switch over `ExchangeResult::currencies`.
- **Estimate line** (Kalandra's form, with the hover text): M3 built `estimate.rs` for it.
- **States**: parse error with raw text, searching, partial, no results ("no listings" text, not blank rows), rate
  limited with a live countdown from `TradeError::RateLimited { until }` (owner answer 11), trade error with Retry.
- **Re-search on change**: plan M4 says re-search when a filter changes; EE2 instead waits for Search. Suggest a short
  debounce (≈ 500 ms after the last edit) plus Enter; owner to choose.
- **Open on the trade site**: one button, `SearchOutcome::query_id`; also on errors.
- **Close**: Escape and focus loss (decision 25 gives the panel focus).

Later:

- Reference price line (poe.ninja price, volume, change): useful, but the estimate covers the decision; `Entry` has
  only `divines` and `details_id` **[data: volume, sparkline, change not kept in `PriceFile`]**.
- Normalized price per row ("(3.2 ex)"): nice when people list in odd currencies; rates exist (`PriceFile::rate`).
- Roll slider: inputs suffice; bounds exist only for uniques.
- "Mods" source panel: debugging aid; sources and `ModifierInfo` exist.
- Listing-type / currency / age popover: fixed to Instant buyout today **[data: no listing-type option in the
  query]**.
- Seller column and "You": not needed to price **[data: no account name config; no last character name in
  `Listing`]**.
- Gem level / gem sockets / quality columns **[data: not in `Listing`]**.
- "in demand", "Gone", note `?` badges **[data: not in `Listing`]**.
- Listing tooltip on Shift **[data: no listed item kept]**.
- "Likely price fixed" box: the estimator already leaves out price fixers.
- Unidentified-unique picker: rare case **[data: no candidate list by base in the item model]**.
- Stack value line: easy once stackables are priced from the file; low value.

Drop: title-bar exchange popover, cursor circle, tips and thanks boxes, item-check links, item editor, built-in browser,
extraction value, related items, rate-limit debug panel, hover-to-search, 900 ms artificial delay, "Reload fallback
data" (our data is synced, not fetched).
