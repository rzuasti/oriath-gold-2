# Plan

**Status:** skeleton only. Next: milestone 0.

Background: [assessment](assessment.md), [decisions](decisions.md), [architecture](architecture.md).

## Milestones

| # | Milestone | Result | Depends on |
| --- | --- | --- | --- |
| M0 | Prototype on Hyprland | Hotkey shows the copied item text over the game | — |
| M1 | Data and parser | `oriath-gold parse` matches EE2's parser tests | — |
| M2 | Trade search | Headless price check for all MVP item kinds | M1 |
| M3 | Prices and estimate | Price service on the homelab; estimated value | M2 |
| M4 | MVP overlay | Replaces EE2 for daily play | M0, M3 |
| M5 | Hardening | A league start without regressions | M4 |
| M6 | Windows | Same features on Windows | M4 |

M0 and M1 are independent and can run in either order or side by side. Do M0 first: it carries the risk.

## M0 — Prototype on Hyprland

Goal: prove the platform layer. Throwaway code is fine; the findings are the deliverable.

- [ ] Layer-shell surface on the overlay layer drawing an egui panel
  - [ ] Try the `wayapp` crate first; write our own smithay-client-toolkit glue if it does not fit
  - [ ] Visible over the game in windowed-fullscreen and in fullscreen
  - [ ] Keyboard focus only after a click in the panel; the game keeps focus otherwise
  - [ ] Clicks outside the panel reach the game
- [ ] Daemon with a Unix socket; `oriath-gold check` and `oriath-gold hide` as clients
- [ ] Hyprland bind in the Lua config that does not swallow the key in other applications
- [ ] Send Ctrl+Alt+C to the game: send-shortcut dispatcher, then virtual keyboard, then XTest
  - [ ] Works while the hotkey's own modifiers are still held
- [ ] Read the item text through the data-control protocol and restore the previous clipboard
  - [ ] Check the Proton clipboard bug Kalandra works around
- [ ] Game window bounds, focus changes and cursor position from Hyprland IPC
- [ ] Hide on: hotkey again, Escape when focused, game losing focus
- [ ] Measure: memory at idle, time from key press to panel, idle CPU
- [ ] Choose the GPU deliberately on the hybrid-graphics laptop

Exit:

- Pressing the hotkey over an item shows its raw text in a panel within 150 ms of the clipboard arriving.
- Works 20 times in a row, with the game windowed and fullscreen.
- The `Platform` trait is revised to what the prototype needed.
- Findings and the chosen methods are written into `architecture.md`; decisions 10 and 11 are confirmed or replaced.

## M1 — Data and parser

- [ ] `scripts/sync-data.sh`: copy EE2's English `items.ndjson` and `stats.ndjson` at a pinned commit into `data/`,
      write `data/PROVENANCE`
- [ ] Data loading and lookup tables (`og-core::data`)
- [ ] Item model (`og-core::item`), from EE2's `ParsedItem.ts`
- [ ] Parser (`og-core::parser`), from EE2's `renderer/src/parser/`
  - [ ] Sections, header, rarity, item class
  - [ ] Modifiers and stat matching, including advanced mod descriptions
  - [ ] Base stats and quality calculations
- [ ] Port EE2's parser tests and fixtures (`renderer/specs/Parser/`) alongside each part
- [ ] `oriath-gold parse`: item text in, JSON out

Exit:

- Every ported EE2 parser test passes.
- `oriath-gold parse` handles one real item of each MVP kind copied from the game.

## M2 — Trade search

Order: rares and magic items, uniques, currency and stackables, then gems, waystones and tablets. Finish each kind
end to end before starting the next.

- [ ] Rate limiter driven by response headers, with state kept across restarts
- [ ] Trade client: search, fetch, bulk exchange, static data (leagues)
- [ ] Record-and-replay fixtures for the client; no live calls in tests
- [ ] Filters from EE2's `price-check/filters/`: item filters, stat filters, pseudo stats, unique rolls, presets
- [ ] Query building from EE2's `trade/pathofexile-trade.ts` and `pathofexile-bulk.ts`
- [ ] From Kalandra: smart default filters for rares, magic crafting bases, waystone search
- [ ] Confirm fetch and exchange work without sign-in
- [ ] `oriath-gold check --json`: item text in, listings out (headless, against the live site, run by hand)

Exit:

- A headless check returns sensible listings for one real item of each MVP kind.
- Ported filter tests pass.
- A burst of checks never draws a rate-limit penalty from the site.

## M3 — Prices and estimate

- [ ] `og-prices`: port Kalandra's price service and its tests (fixtures replay poe.ninja responses)
- [ ] Flake outputs: `og-prices` package and a NixOS module (timer plus output folder)
- [ ] Deploy on the homelab behind the ingress
- [ ] `og-core::prices`: download and cache the league file; currency conversion to divines
- [ ] Reference price lookup for currency, uniques and gems
- [ ] `og-core::estimate`: port Kalandra's `suggested-price.ts` and its tests
- [ ] Estimate and reliability in `oriath-gold check --json`

Exit:

- The homelab serves fresh price files hourly for the current leagues.
- The estimate matches Kalandra's on the same recorded listings.

## M4 — MVP overlay

- [ ] Price-check panel: item header, filters with toggles and min/max, listings, estimate and reliability
- [ ] States: loading, no results, rate-limited (with countdown), offline, parse failure
- [ ] Re-search when a filter changes; cancel requests when hidden
- [ ] Open the search on the trade site in the browser
- [ ] Config file: league, hotkey commands, game window class, GPU, price service URL
- [ ] Panel placed on the cursor's side of the game window
- [ ] Flake outputs: `oriath-gold` package, a user service for the daemon
- [ ] Dotfiles: add the package, the binds and layer rules; keep EE2 installed as fallback
- [ ] Review the `Platform` trait against the Windows design before closing the milestone

Exit:

- A week of normal play using only this tool, with every wrong price check captured as a fixture.
- Idle memory and CPU are recorded and beat EE2's.

## M5 — Hardening

- [ ] Log file with enough detail to replay a failed check
- [ ] Runbook: data refresh for a patch or a new league (sync, test, fix, release)
- [ ] `cargo-deny` for licenses and advisories in CI
- [ ] Tagged releases built by CI
- [ ] Remove EE2 from the dotfiles

Exit: one patch and one league start handled with the runbook alone.

## M6 — Windows

- [ ] Windows `Platform` backend: `SetWinEventHook` for the game window, `RegisterHotKey` or a keyboard hook,
      `SendInput` for the copy keys, clipboard
- [ ] winit host for the egui views: layered, always on top, no activation, click-through outside the panel
- [ ] Focus handling on show and hide (the workarounds APT and EE2 use)
- [ ] Windows build in CI; zipped release
- [ ] Decide on code signing and an installer once it works

Exit: the M4 checklist passes on Windows with the game in windowed fullscreen.

## Later, unordered

- Sign-in (`POESESSID`, then a webview) for per-account rate limits
- More languages
- Widgets (timers, images, item search)
- Stash pricing and anything else that needs screen reading (grey area under GGG's rules; decide then)
- An X11 backend for other Linux desktops

## Every patch and league

1. Run the data sync against EE2's latest release.
2. Run the tests; fix parser and filter breakage.
3. Price-check one item of each kind in the game.
4. Add new leagues to the price service.
