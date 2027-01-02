# Plan

**Status:** M0, PS, M1, M2 and M3 done (a real logbook still to check, #9). M4 is built and tested in the game; left: the
owner's dotfiles change and a week of play. M5: left are the `0.1.0` release after that week, removing EE2, and a first
patch and league start with the runbook. Next: M6.

Background: [assessment](assessment.md), [decisions](decisions.md), [architecture](architecture.md).

## Milestones

| # | Milestone | Result | Depends on |
| --- | --- | --- | --- |
| M0 | Prototype on Hyprland | Hotkey shows the copied item text over the game | — |
| PS | Port scope review | Owner-approved list of what is ported, dropped and deferred | — |
| M1 | Data and parser | `oriath-gold parse` matches EE2's in-scope parser tests | PS |
| M2 | Trade search | Headless price check for all MVP item kinds | M1 |
| M3 | Prices and estimate | Price service on the homelab; estimated value | M2 |
| M4 | MVP overlay | Replaces EE2 for daily play | M0, M3 |
| M5 | Hardening | A league start without regressions | M4 |
| M6 | Windows | Same features on Windows | M4 |

M0 is independent of PS and M1 and can run side by side with them. Do M0 first: it carries the risk. PS is reading
and review only, so it fits alongside.

## Porting process

No port is a line-by-line translation. M1–M3 work in units (one upstream module or feature at a time), and every
unit goes through these steps in order:

1. **Read** the upstream code and its tests at the pinned commit.
2. **Review before.** Judge the upstream code on the five criteria below and list what must not be carried over.
3. **Scope.** Mark each feature and piece of logic in the unit as port, drop or defer. Anything PS did not already
   settle is confirmed with the owner before it is ported.
4. **Design.** Decide the Rust shape (types, module boundaries, errors) from what the code has to do, not from how
   upstream is laid out. Present the review findings and the design to the owner.
5. **Port**, with the upstream tests for the behaviour in scope. Tests for dropped behaviour are not ported.
6. **Review after.** Judge the Rust code on the same five criteria and check parity: ported tests pass and every
   deliberate difference from upstream is listed in [architecture](architecture.md#provenance). Fix the findings
   before ticking the unit.

Review criteria:

- **Security:** everything from outside is untrusted (item text from the clipboard, trade-site and poe.ninja
  responses, price files, the config). Check parsing limits, URL and query building, file writes, and that secrets
  never reach logs.
- **Efficiency:** no repeated work per price check (compiled patterns, lookup tables), no needless copies of the data
  tables, nothing that blocks the UI thread.
- **Design and separation of concerns:** the crate rules hold; upstream's UI state, Electron plumbing and translation
  layers do not leak into `og-core`.
- **Simplicity:** no dead paths, no PoE 1 leftovers, no options nobody sets.
- **Scope:** only what the agreed scope lists.

## M0 — Prototype on Hyprland

Goal: prove the platform layer. Throwaway code is fine; the findings are the deliverable.

- [x] Deploy a working-tree build to the gaming host: `scripts/deploy.sh` ([decision 24](decisions.md))
  - [x] Tried end to end on umbu
- [x] Layer-shell surface on the overlay layer drawing an egui panel
  - [x] Try the `wayapp` crate first; write our own smithay-client-toolkit glue if it does not fit (own glue,
        [decision 29](decisions.md))
  - [x] Visible over the game in windowed-fullscreen and in fullscreen
  - [x] ~~Keyboard focus only after a click in the panel~~: the panel takes focus while shown ([decision 25](decisions.md))
  - [x] Clicks outside the panel reach the game
- [x] Daemon with a Unix socket; `oriath-gold check` and `oriath-gold hide` as clients
- [x] ~~Hyprland bind that does not swallow the key in other applications~~: Super+D is ours everywhere
      ([decision 28](decisions.md))
- [x] Send the copy keys to the game: Ctrl+C as key events through Hyprland's `send_key_state` ([decision 27](decisions.md))
  - [x] Works while the hotkey's own modifiers are still held
- [x] Read the item text through the data-control protocol and restore the previous clipboard
  - [x] Read the item text (advanced mod descriptions included)
  - [x] Previous clipboard restored
  - [x] Proton clipboard bug: a marker is written before the copy keys, as Kalandra does
- [x] Game window bounds, focus changes and cursor position from Hyprland IPC
- [x] Hide on: hotkey again, Escape when focused, game losing focus
- [x] Measure: memory at idle, time from key press to panel, idle CPU ([findings](architecture.md#m0-findings))
- [x] Choose the GPU deliberately on the hybrid-graphics laptop: the low-power adapter (Intel on umbu)

Exit:

- [x] Pressing the hotkey over an item shows its raw text in a panel within 150 ms of the clipboard arriving.
- [x] Works 20 times in a row, with the game windowed and fullscreen (45 in a row on umbu).
- [x] The `Platform` trait is revised to what the prototype needed.
- [x] Findings and the chosen methods are written into `architecture.md`; decisions 10 and 11 are confirmed
      ([decisions 29, 30](decisions.md)).

## PS — Port scope review

Goal: agree what is worth porting before any of it is ported. Reading and review only; no code.

- [x] Inventory EE2 at the pinned commit by feature: parser, filters, query building, data shape. For each: size,
      what it depends on, what it is for
- [x] The same for Kalandra: estimator, filter extras, waystone search, price service
- [x] Flag what exists only for PoE 1, other languages, Electron or Vue plumbing, sign-in, or settings this tool will
      not have
- [x] Propose port, drop or defer for each entry, with the reason
- [x] Review the list with the owner ([port-scope](port-scope.md), [decision 26](decisions.md))
- [x] Record the outcome: a row in [decisions](decisions.md), M1–M3 task lists trimmed to match, dropped and deferred
      items listed under the milestone they would have belonged to

Exit:

- The owner has approved the scope list.
- The M1–M3 task lists below match it.

## M1 — Data and parser

- [x] `scripts/sync-data.sh`: copy EE2's English `items.ndjson` and `stats.ndjson` at a pinned commit into `data/`,
      write `data/PROVENANCE`
- [x] Review before and design for the data shape, item model and parser ([porting process](#porting-process));
      findings and design presented to the owner ([design](ports/m1-data-and-parser.md),
      [decision 31](decisions.md))
- [x] Data loading and lookup tables (`og-core::data`)
- [x] Item model (`og-core::item`), from EE2's `ParsedItem.ts`
- [x] Parser (`og-core::parser`), from EE2's `renderer/src/parser/`
  - [x] Game labels as English constants (not synced data); added per part
  - [x] Sections, header, rarity, item class, names, flags, requirements
  - [x] Modifiers and stat matching, including advanced mod descriptions
  - [x] Base stats and quality (q20 calculations moved to M2 with their consumers)
  - [x] Gems, stack sizes, waystones, trials, Expedition Logbooks
  - [x] Rune sockets: counts and rune identification (rune tables in `og-core::data`)
- [x] Port EE2's parser tests and fixtures (`renderer/specs/Parser/`) alongside each part
- [x] `oriath-gold parse`: item text in, JSON out
- [x] Review after: findings fixed, differences from upstream recorded

Dropped ([port-scope](port-scope.md)): other languages and the language detector, PoE 1 sections, the item editor and
saved runes, the index builder, base percentile.

Exit:

- [x] Every EE2 parser test for behaviour in scope is ported and passes.
- [x] The review after has no open findings.
- [x] `oriath-gold parse` handles one real item of each MVP kind copied from the game (2026-12-26; kept as fixtures
      in `crates/core/tests/fixtures/game/`). The Expedition Logbook waits for a real one
      ([#9](https://github.com/rzuasti/oriath-gold-2/issues/9)).

## M2 — Trade search

Order: rares and magic items, uniques, currency and stackables, then gems, waystones and tablets. Finish each kind
end to end before starting the next.

- [x] Review before and design for the filters, query building and Kalandra's filter extras
      ([porting process](#porting-process)); findings and design presented to the owner
      ([design](ports/m2-trade-search.md), [decision 32](decisions.md))
- [x] Rate limiter driven by response headers, with state kept across restarts; with no known rules, one request at a
      time until headers arrive
- [x] Trade client: search, fetch, bulk exchange, static data (leagues)
- [x] Trade-site data fallback: items and stats missing from the synced data, with the parser's stat fallback
      (downloaded and cached by the app for 24 h)
- [x] Record-and-replay fixtures for the client; no live calls in tests (`check --record`)
- [x] Filters from EE2's `price-check/filters/`: item filters, stat filters, pseudo stats, item properties, waystone
      properties, anointments, presets, Mageblood; with `statSourcesTotal` and `translateStatWithRoll` from
      `parser/modifiers.ts` and `parser/calc-q20.ts` (their only consumers)
- [x] Query building from EE2's `trade/pathofexile-trade.ts` and `pathofexile-bulk.ts`, with Kalandra's query tests
      and recorded cases
- [x] From Kalandra: value filters (smart defaults), mismatched damage, base resistance total, waystone bonuses
- [x] Config keys: smart defaults on/off, stat roll range, collapse by account (config file; read by the filters
      as they land)
- [x] Confirm fetch and exchange work without sign-in (2026-12-26)
- [x] `oriath-gold check --json`: item text in, listings out (headless, against the live site, run by hand;
      one real item of each MVP kind checked 2026-12-27, the logbook waits for #9)
- [x] Review after, per item kind: findings fixed, differences from upstream recorded

Deferred ([port-scope](port-scope.md)): listing tooltip (until a view needs it). Result cache: added in M4 (decision 35). Dropped: PoE 1 kinds,
Kalandra's not-cannon filter and its duplicate waystone code, sign-in.

Exit:

- A headless check returns sensible listings for one real item of each MVP kind.
- Ported filter tests pass, for the behaviour in scope.
- The review after has no open findings.
- A burst of checks never draws a rate-limit penalty from the site. Not run by hand: closed on the limiter's tests
  (owner, 2026-12-27).

## M3 — Prices and estimate

- [x] Review before and design for the price service and the estimator ([porting process](#porting-process));
      findings and design presented to the owner ([design](ports/m3-prices-and-estimate.md), [decision 33](decisions.md))
- [x] `og-prices`: port Kalandra's price service and its tests (fixtures replay poe.ninja responses)
- [x] Flake outputs: `og-prices` package and a NixOS module (timer plus output folder)
- [x] Deploy on the homelab behind the ingress
- [x] Category map, ported from Kalandra's `namespaceMap.json` as a Rust table in `og-core::prices`
- [x] `og-core::prices`: port Kalandra's `Prices.ts` and its tests (download and cache the league file, currency
      conversion to divines)
- [x] Reference price lookup for currency, uniques and gems (EE2's `getDetailsId.ts`, without the unique variant table)
- [x] `og-core::estimate`: port Kalandra's `suggested-price.ts` and its tests
- [x] Estimate and reliability in `oriath-gold check --json`
- [x] Review after: findings fixed, differences from upstream recorded

Deferred ([port-scope](port-scope.md)): price history, estimate text (an M4 view). Dropped: EE2's price file client,
poeprices, the unique variant table (re-added per misprice), the service's schedule loop and Docker files.

Exit:

- The homelab serves fresh price files hourly for the current leagues.
- The estimate matches Kalandra's on the same recorded listings.
- The review after has no open findings.

## M4 — MVP overlay

- [x] Design: panel, daemon, search flow, config, packaging ([design](ports/m4-overlay.md), [decision 34](decisions.md))
- [x] Price-check panel: item header, filters with toggles and min/max, listings, estimate and reliability
- [x] States: loading, no results, rate-limited (with countdown), offline, parse failure
- [x] Search again from the Search button or Enter after a filter change (EE2); cancel requests when hidden
- [x] Open the search on the trade site in the browser
- [x] Config file: league, game window class, price service URL (no GPU or hotkey keys: decision 34)
- [x] Panel placed on the cursor's side of the game window
- [x] Flake outputs: `oriath-gold` package, a home-manager module with a user service for the daemon
- [ ] Dotfiles (by the owner, from a list the app's docs give): add the package, the binds and layer rules; keep EE2
      installed as fallback
- [x] Review the `Platform` trait against the Windows design before closing the milestone
      ([findings](architecture.md#review-against-the-windows-design-m4))

Exit:

- A week of normal play using only this tool, with every wrong price check captured as a fixture.
- Idle memory and CPU are recorded (2026-12-28: 162 MB resident, 35 MB of it private; no measurable CPU over 20 s).
  The owner dropped the comparison with EE2.

## M5 — Hardening

- [x] Log file with enough detail to replay a failed check ([check log](architecture.md#check-log))
- [x] [Runbook](runbook.md): data refresh for a patch or a new league (sync, test, fix, release)
- [x] `cargo-deny` for licenses and advisories, in `scripts/check.sh`
- [ ] First tagged release, `0.1.0`, after the week of play ([steps](runbook.md#release), #10)
- [x] Remove EE2 from the dotfiles

Exit: one patch and one league start handled with the runbook alone.

## M7 — Stash prices

Before M6, at the owner's ask (2026-12-28). How it works: [stash prices](architecture.md#stash-prices).

- [x] Account search and listings with their place in the stash; listing to item text (from Kalandra)
- [x] Background share of the request limits
- [x] Background job: read the tab, price each item, keep the prices across restarts
- [x] Marks over the tab, click-through; `oriath-gold stash` and `stash --json`
- [x] A last read of the tab after the game closes
- [ ] Check in the game: the marks sit on the cells, keys and clicks reach the game, Super+D works over them
- [ ] A few hours of play without a block from the trade site
- [ ] Check in the game after the overlay's host change (one connection and GPU device for the panel and the marks):
      both show and hide, tooltips and the countdown run on real time, a new item opens scrolled to the top with empty
      fields, and the daemon exits when Hyprland does
- [x] Bind Super+F in the dotfiles
- [x] Sign-in for the account search ([decision 48](decisions.md))
- [x] Check in the game: the key opens the login, and the tab is read after it
- [x] Sign-in for the exchange ([decision 50](decisions.md))

Exit: a full dump tab priced and sorted with the marks alone.

## M6 — Windows

- [ ] Windows `Platform` backend: `SetWinEventHook` for the game window, `RegisterHotKey` or a keyboard hook,
      `SendInput` for the copy keys, clipboard
- [ ] winit host for the egui views: layered, always on top, no activation, click-through outside the panel
- [ ] Focus handling on show and hide (the workarounds APT and EE2 use)
- [ ] GitHub Actions: `scripts/check.sh`, a Windows build and a zipped release
- [ ] Decide on code signing and an installer once it works

Exit: the M4 checklist passes on Windows with the game in windowed fullscreen.

## Later, unordered

- Sign-in for every request, for per-account rate limits (the stash search and the exchange have it)
- More languages
- Widgets (timers, images, item search)
- Anything that needs screen reading (grey area under GGG's rules; decide then)
- An X11 backend for other Linux desktops

## Every patch and league

Follow the [runbook](runbook.md).
