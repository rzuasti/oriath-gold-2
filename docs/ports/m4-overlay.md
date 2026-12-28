# M4 design: MVP overlay

Design ([porting process](../plan.md#porting-process), steps 3–4) for M4. No Rust code yet. EE2's Vue views are not
ported; the panel does what EE2's does where it matters ([review-ee2-ui](m4/review-ee2-ui.md), the inventory).

## 1. Header

- Unit: M4: the price-check panel in egui, the daemon that runs checks and searches, the config keys, placement,
  the flake's app package and user service, the `Platform` trait review.
- Upstream: EE2 `a025aebe` (MIT) `price-check/` views, for behaviour only; Kalandra `32381f70` (AGPL-3.0) for the
  estimate line.
- Date: 2026-12-27.

## 2. What exists

- The daemon (`crates/app/src/daemon.rs`) is the M0 prototype: Super+D runs `oriath-gold check`, which messages the
  daemon; a worker thread copies the item; the main thread shows its raw text in a fixed 480 × 320 panel.
- `check --json` (`crates/app/src/check.rs`) does the whole price check headless: parse, presets, search or
  exchange, reference price, estimate.
- The overlay host (`og-platform::hyprland::overlay`) redraws on Wayland input only; nothing can ask it to redraw
  when results arrive.
- Placement on the cursor's side of the game window is done and tested (`crates/app/src/placement.rs`).

## 3. Design

### Threads and messages

- **Main thread:** the overlay event loop and the panel state (`og_ui::Panel`). Never blocks.
- **Worker thread:** one tokio current-thread runtime that owns a `Pricer`: game data, trade lists, the trade
  `Client` with its limiter (saved on exit and after each search), the price file and its refresh rule.
- **Pricer** is the code `check --json` uses today, moved to `crates/app/src/pricer.rs`; `check --json` becomes a
  thin wrapper, so the headless command keeps testing the same path.
- UI to worker: `Job::Check { text }`, `Job::Search { generation, item filters, stat filters }`, `Job::Cancel`.
- Worker to UI: `Update::Item { item header, presets, reference }`, `Update::Results { generation, rows or offers,
  estimate }`, `Update::RateLimited { generation, until }`, `Update::Failed { generation, error }`.
- Every search carries a generation; an update from an older one is dropped. Hiding the panel sends `Job::Cancel`,
  which drops the running search's future (requests in flight are abandoned, not waited for).
- The overlay gets `request_redraw()`: a worker update wakes the loop and redraws once. A countdown asks egui for a
  repaint after a second, which the host already honours (no timer otherwise).

### Panel (`og-ui`)

`og_ui::price_check(ui, &mut Panel) -> Vec<Action>`; the panel state is plain data, the view does no I/O.

Top to bottom (the must-have cut of the inventory, §7):

1. Header: item name and base, rarity colour; the preset switch (Default / Base item / Exact) when there are two.
2. Item filters row: chips for category or base, rarity, item level, quality, rune sockets, gem level, waystone
   tier, area level, points, stack, corrupted and the other flags; each toggles on click, numbers editable.
3. Stat filters: one row each with a checkbox, the text, tier badge, min and max fields (typing; focusing a field
   turns the filter on; right-click clears it); element and empty-slot choices; hidden filters behind a "show
   hidden (n)" line with each reason; unknown modifiers listed, greyed.
4. Prices, on one line under the header (owner, 2026-12-28; not above the results): the reference price from the price
   file ("poe.ninja X div"; for a stack "X div each | Y div for n"), then the estimate (Kalandra), "~X div (low–high)"
   with the reliability in its colour. Values in divines, with the exalted or chaos form when below one divine (the
   M3 deferred display conversion, ported here from Kalandra's `autoCurrency` rule).
5. Results: the listings table (price, stack, item level, age, seller's online state; grouped rows show "×n") or
   the exchange table (rate, stock, per currency); the total matched; "Load more" while some are left.
6. Footer: open on the trade site, close.

States: loading (spinner over the last results), no results ("No listings match"), rate limited ("Rate limited,
retry in N s" with a live countdown; the search button waits), offline or failed (the error, and retry), parse
failure ("Not an item", with the first line of the text), no game focus (nothing shown, as today).

### Searching

- On a check, items with a poe.ninja price, rares and magic items wait for Search or Enter; the others search at
  once (decision 37).
- A search loads 10 listings; "Load more" adds the next 10 below them (decision 37).
- After a filter edit the results clear and a Search button shows; it or Enter searches (answer 1, as EE2).
- Open on the trade site: `https://www.pathofexile.com/trade2/search/poe2/<league>/<query id>` (or `exchange/…`),
  opened through a new `Platform::open_url` (`xdg-open` on Hyprland). The panel hides after.

### Size and placement

- The panel grows with its content up to a maximum height (two thirds of the game window), width fixed at 460
  logical pixels; placement stays EE2's rule.

### Config keys (added to `config.toml`)

- `game_class` (default `steam_app_2694490`); replaces `OG_GAME_CLASS`.
- `price_service` (M3, done).
- `budget_requests` and `budget_seconds` (default 20 in 180; decision 38).
- **Question 2** for the GPU key and the hotkey line of the plan.

### Packaging

- The flake already builds the app (`packages.default`). Add a user service for the daemon: **question 3**.
- Dotfiles (package, Hyprland bind, layer rules): in the owner's dotfiles repo, outside this one (**question 4**).

### Platform trait review

Before closing M4: check the trait (`focused_game_window`, `cursor_position`, `copy_item_text`,
`watch_game_focus`, the new `open_url`) and the overlay host against the Windows design (Win32 hooks, `SendInput`,
a winit window); record the result in architecture.

## 4. Tests

- `og-ui`: view tests with `egui_kittest`-style headless runs if cheap, else state tests: actions from clicks on a
  `Panel`, the generation rule, the countdown text, the divine display rule (Kalandra's cases).
- `oriath-gold`: the pricer over the replayed trade fixtures (one per kind), the job and update flow with a fake
  pricer, the config keys.
- The daemon itself and the overlay stay hand-tested (CLAUDE.md exemption), against a checklist in the plan.

## 5. Later (not in M4)

From the inventory: listing type, currency and listing-age options; seller names and whispers; gem level and
quality columns; "in demand" and note badges; the listing tooltip; the unidentified-unique picker; reference price
volume and trend.

## 6. Questions for the owner

| # | Question | Options | Recommendation |
| --- | --- | --- | --- |
| 1 | Search after a filter edit | (a) EE2: clear results, Search button or Enter; (b) automatic after 500 ms without edits, plus Enter | (b): fewer clicks; the limiter refuses a search that would wait, so typing cannot draw a penalty |
| 2 | GPU and hotkey config keys | (a) drop both: the low-power adapter is fixed (decision 29) and the bind lives in Hyprland's config; (b) add them | (a) |
| 3 | Daemon service | (a) a home-manager module with a systemd user service; (b) a plain user unit file in the package | (a) if the dotfiles use home-manager |
| 4 | Dotfiles changes | (a) the owner does them; (b) point me at the repo | |

## 7. Owner answers (2026-12-27)

| # | Answer |
| --- | --- |
| 1 | **As EE2**: an edit clears the results and shows Search; the Search button or Enter searches. No automatic re-search |
| 2 | Drop both: only `game_class` is added (and `price_service`, M3) |
| 3 | A home-manager module with a systemd user service for the daemon |
| 4 | The owner makes the dotfiles changes; the app lists what to add |

