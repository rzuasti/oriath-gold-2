# Decisions

Newest at the bottom. Change a decision by adding a row that replaces it, not by editing the old one.

## Decided with the owner (2026-12-25)

| # | Decision | Choice | Consequence |
| --- | --- | --- | --- |
| 1 | Platforms | Hyprland first. Windows is a planned phase after the MVP. | Platform code sits behind a trait from day one. No X11 backend planned. |
| 2 | UI framework | egui on a layer-shell surface (smithay-client-toolkit), not winit. | Views are plain egui; the same views run under winit on Windows later. |
| 3 | Audience | Personal tool, public source. | English only, config file instead of a settings UI, Nix flake as the install path. No support promises. |
| 4 | License | AGPL-3.0-only. | Code may be ported from Kalandra as well as from EE2/APT. See [provenance rules](architecture.md#provenance). |
| 5 | Port base | EE2 for the parser, filters, tests and data; Kalandra only for the estimator, smart default filters and waystone search. | Data refreshes follow EE2 releases. |
| 6 | Reference prices | Own price service on the homelab. | A Rust port of Kalandra's price service lives in this workspace (`og-prices`). |
| 7 | MVP scope | Rares and magic items, uniques, currency and stackables, gems, waystones and tablets. | The MVP is larger than the proposal's; see [plan](plan.md). |
| 8 | Hosting | GitHub, with GitHub Actions. | CI in `.github/workflows/`. |

## Defaults chosen without asking

Each is cheap to change before the milestone named.

| # | Decision | Choice | Why | Revisit by |
| --- | --- | --- | --- | --- |
| 9 | Trade-site sign-in | None in the MVP. | Anonymous search works today ([assessment](assessment.md#what-was-checked)). | When it stops working |
| 10 | Hotkeys | A Hyprland bind runs `oriath-gold check`, which messages the daemon over a Unix socket. | No global key grabbing on Wayland; the same command is the test entry point. | M0 |
| 11 | Renderer | wgpu, with `egui_glow` as fallback if memory is too high. | Shared with the Windows host later. | M0 |
| 12 | Async and HTTP | tokio on a worker thread, reqwest with rustls. | Standard; the UI thread stays free. | M2 |
| 13 | Game data | EE2's built English `items.ndjson` and `stats.ndjson`, synced by script at a pinned commit and committed under `data/`. | Reproducible builds; a data refresh is a reviewable diff. | M1 |
| 14 | Price service shape | Runs once and exits; systemd timer hourly; static files behind the homelab's ingress. | Fits the homelab (NixOS, no Docker); nothing to keep running. | M3 |
| 15 | Configuration | One TOML file under `$XDG_CONFIG_HOME/oriath-gold/`. | No settings UI in the MVP. | M4 |
| 16 | Toolchain | Stable Rust from the Nix dev shell; edition 2024; no pinned toolchain file. | Matches the other projects on this machine. | — |

## Conventions taken from the owner's other Rust projects (2026-12-25)

Rows 17–19 and 21 were decided with the owner; row 20 was chosen without asking.

| # | Decision | Choice | Consequence |
| --- | --- | --- | --- |
| 17 | Test scope | Tests for every new or changed component, except the M0 prototype and the `og-platform` backends. | Those two are tested by hand against the plan's checklist. |
| 18 | Follow-ups | Milestone tasks in [plan](plan.md); anything outside it as a GitHub issue with a due date. Never agent memories. | Work can move between workstations. GitHub issues have no due-date field, so the date goes in the body. |
| 19 | Errors and logs | Typed error enums derived with `thiserror`; `tracing` for logs. | `thiserror` is a workspace dependency from the skeleton on. |
| 20 | CI toolchain | CI installs the rustc version the Nix dev shell has (`RUST_VERSION` in `ci.yml`). Refines 16. | Bump it with `flake.lock`. A new stable clippy cannot fail CI on its own. |
| 21 | CI | None for now: `scripts/check.sh` runs locally, which is faster. Replaces 20 and the Actions part of 8. | GitHub Actions comes back when something needs it (plan M5, M6); pin its Rust to the dev shell's then. |

## Decided with the owner (2026-12-26)

| # | Decision | Choice | Consequence |
| --- | --- | --- | --- |
| 22 | Input path on Hyprland | Wayland-native only; avoid XWayland where possible. Confirms 10: the hotkey is a Hyprland bind that runs `oriath-gold check`. | Rejected: grabbing the key through XWayland, which is how EE2 does it (Electron forced to X11, key grab on the X server, works while the X11 game is focused). XTest stays the last candidate for the copy keys. On Windows the daemon captures the key itself (M6). |
| 23 | Porting method | No line-by-line ports. Each unit is reviewed before and after for security, efficiency, design and separation of concerns, and simplicity; its scope is agreed with the owner first. | New phase PS (port scope review) before M1; M1–M3 gain review tasks and exit criteria. Upstream-test parity covers only behaviour in scope. Differences from upstream are logged in [architecture](architecture.md#provenance). |
| 24 | Testing in the game | Build on the dev machine, `nix copy` to the gaming host, restart a transient user unit there (`scripts/deploy.sh`). Hosts that receive dev builds trust the user in `nix.settings.trusted-users`. | No commit, push or NixOS switch per change. The flake gains its `oriath-gold` package now, ahead of M4. |
| 25 | Overlay focus | The panel takes exclusive keyboard focus while shown, as EE2's window does. Replaces the M0 goal "keyboard focus only after a click". | Over PoE 2 (XWayland, Proton) no pointer event reaches an `OnDemand` panel: the focused game holds the pointer. Taking focus releases it; Escape and clicks work, and the game has its input back as soon as the panel hides. |
| 26 | Port scope | The list in [port-scope](port-scope.md), from the owner's answers. Extends 5: from Kalandra also the price file client (`Prices.ts`), the price service's category map, `base-item-resistance.ts` and its query tests. Extends 7: trials (Djinn Barya, Inscribed Ultimatum) and Expedition Logbooks are MVP kinds. | About 12.5k upstream lines to port. In the MVP: the trade-site data fallback, rune identification, Mageblood handling. Dropped: the item editor, other languages, PoE 1 content. The parser's game labels are English constants in `og-core`, not synced data. M1–M3 task lists follow the list. |
| 27 | Copy keys | Ctrl+C as real key events through Hyprland's `send_key_state` dispatcher, Ctrl released 10 ms after C. Replaces Ctrl+Alt+C and the candidate order (send-shortcut, virtual keyboard, XTest). | Works over IPC with no extra protocol, while the bind's modifiers are held. Alt pins the tooltip in PoE 2 and adds nothing: Ctrl+C already copies the advanced descriptions (as EE2 sends it). |
| 28 | Hotkey bind | Super+D, a plain Hyprland bind that swallows the key in every application. Replaces the M0 goal of a bind that passes the key on. | Nothing to build; Super+D is unavailable to other applications. |
| 29 | Overlay host | Our own layer-shell host on smithay-client-toolkit and egui-wgpu, replacing `wayapp`. Confirms 11: wgpu, asking for the low-power adapter. | Same code on single- and hybrid-GPU machines; one GPU device for the daemon's life; typed errors. `og-platform` holds the only `unsafe` (the wgpu surface from raw Wayland pointers). |
| 30 | Hotkey path (M0 exit) | Confirms 10 and 22: a Hyprland bind runs `oriath-gold check`, which messages the daemon over its Unix socket. | Measured on umbu: the panel is drawn 28–30 ms after the request reaches the daemon; 45 checks in a row without a failure. |
| 31 | M1 design | [ports/m1-data-and-parser](ports/m1-data-and-parser.md): embedded tables parsed once into indexed maps; `parse(text, &data, trade) -> Result<Item, ParseError>` with EE2's step pipeline; limits on the item text; a line that does not parse is skipped and logged, not fatal; `TowerShield` rune effects map to shields; fixtures as Rust consts, trade snapshots committed. | Unused units dropped (see port-scope). Differences from upstream are recorded in [architecture](architecture.md#provenance) as each part lands. |
| 32 | M2 design | [ports/m2-trade-search](ports/m2-trade-search.md): filters as typed presets (`presets(item, data, opts)`), a pure query builder, a trade client behind a `Transport` trait, and our own rate limiter (per policy, no retry, state kept across restarts). Owner answers there; notably waystones follow Kalandra's flow, every kind searches at once, and an unlisted league refuses to search. | EE2's limiter breaks the project's rate-limit rules; typed models replace fake ids and string keys; tests replay recorded responses. |
| 33 | M3 design | [ports/m3-prices-and-estimate](ports/m3-prices-and-estimate.md): `og-prices` runs once over `og-core`'s transport and price file types; `og-core::prices` parses the file into an index and maps items to entries; `og-core::estimate` is a pure port of Kalandra's estimator; the app caches the file on disk (config key `price_service`). The category table moves to `og-core` (replaces port-scope answer 10). A 429 stops a service run and the hourly timer is the wait. The service prices one league, the current softcore trade league, set by `--league`. | Both ends share one table and one set of types; `og-core` stays headless; the owner accepted not honouring a `Retry-After` past the next hourly run. |
| 34 | M4 design | [ports/m4-overlay](ports/m4-overlay.md): a worker thread owns a `Pricer` (the `check --json` path, shared); the panel is plain state drawn by `og-ui`; searches carry a generation and are dropped when hidden. After a filter edit the panel waits for Search or Enter, as EE2. No GPU or hotkey config keys. A home-manager module runs the daemon. | One price-check path for the headless command and the panel; the owner prefers EE2's explicit search; the GPU and the bind are already settled elsewhere. |
| 35 | Result cache | The app keeps the results of a search or exchange request for 5 minutes, in memory (EE2's lifetime). Results cut short by the rate limits are not kept. Replaces the deferral in port-scope. | Checking an item again cost a full search and two fetches; the site blocked us for 600 s during the first in-game tests. |
| 36 | Search on a check | Items priced on the exchange (currency and other stackables) show the poe.ninja price and search only on the Search button or Enter. Without a poe.ninja price they search at once, as every other kind. Changes 32. | The poe.ninja price is enough most of the time, and each search counts against the site's limits. |
| 37 | Fewer trade requests | A check loads one page of 10 listings (a second only when the first gives fewer than 5 rows), with a "Load more" button. Every item with a poe.ninja price (uniques, gems, tablets too), every rare and every magic item waits for the Search button or Enter. Extends 36, changes 32. | Cloudflare, in front of the trade site, blocked us for 600 s twice on 2026-12-28, with no rule named and the published limits far off: 25 and 26 requests in the 3 minutes before. Rejected: posing as a browser. |
| 38 | Request budget | At most 20 requests to the trade site in any 3 minutes, on top of the site's own limits; a config setting. An exception to "never hard-code limits": it only makes us send less. | The site does not publish what its edge blocks. Lowest count at a block: 26 in 3 minutes; no single limit fits both blocks exactly, so the number is a cautious guess, to be adjusted from the logged counts. |
| 39 | Check log | The daemon keeps every check and search as JSON lines on the machine it runs on ([architecture](architecture.md#check-log)): item text, filters, request, listings, estimate. No sellers' names; 10 MB and one older file. | A wrong price can be replayed and made a fixture after the fact, without copying the item again. The journal stays for timings and errors. |
| 40 | Checks and releases before M6 | No CI until Windows. `cargo-deny` runs in `scripts/check.sh`; a release is a version bump and a git tag, installed through the flake ([runbook](runbook.md#release)). Refines 21; replaces the CI part of plan M5. | Nobody downloads a build yet. The check needs the network for the advisories. A new advisory can fail it with no change of ours: upgrade, replace, or ignore it in `deny.toml` with a reason. |
| 41 | Stash prices | The daemon prices one public stash tab in the background ([architecture](architecture.md#stash-prices)): the first trade requests without a key press. They fill at most 70% of every limit, wait while a price check is open, and stop for 10 minutes or more after a block. Gems, currency and other stackables take the poe.ninja price; everything else is searched, uniques by every roll that varies. The marks are drawn on the key without looking at the screen. | Rolls and modifiers set the price of uniques, tablets and waystones, so a price by name is worthless (owner). The rest of the limits keeps Super+D working. No screen reading or input: with another tab open the marks are simply wrong (owner accepts). |
| 42 | Quick sale prices | Stash prices ask the cheapest instant buyout among a search's first listings, each seller once; one or two sellers under half the next price are left out, three are the market. When that price has been up for a day, 25% less. What is then worth less than `trash_below` is trash. Changes 41; Super+D keeps its estimate. | The owner wants dump-tab items sold within a day and rather cheap than unsold. Searches ask for instant buyouts only, as before. |
| 43 | Background pace | Stash pricing sends nothing while 18 requests, the user's included, went out in the last 10 minutes, on top of decision 41's share. The tab is read every 30 minutes, or on the key after 5. | Cloudflare blocked us for 600 s at 36 requests in 10 minutes and 22 in 5, with only 9 in the last 3: steady traffic counts, not just bursts. The number is a cautious guess, about half of that. |
