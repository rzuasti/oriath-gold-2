# Architecture

Target design. Parts marked *(M0)* are settled by the prototype; see [plan](plan.md).

## Crates

| Crate | Folder | Role | May depend on |
| --- | --- | --- | --- |
| `og-core` | `crates/core` | Item parser, game data, trade filters, trade client, rate limiter, reference prices, estimator | Nothing in this workspace |
| `og-platform` | `crates/platform` | Game window tracking, copy keys, clipboard, the overlay surface that hosts egui | egui (as a host only) |
| `og-ui` | `crates/ui` | egui views | `og-core` |
| `oriath-gold` | `crates/app` | The binary: daemon, socket commands, headless commands | All of the above |
| `og-login` | `crates/login` | The trade site's login window (GTK 4, WebKitGTK), run by `oriath-gold` as a process of its own | Nothing in this workspace |
| `og-prices` | `crates/prices` | Price service for the homelab | `og-core` (price file types, category table, HTTP transport) |

Rules:

- `og-core` has no platform, windowing or UI dependency, and runs headless.
- `og-platform` has no pricing logic. It knows nothing about items.
- `og-ui` does no I/O. A view takes state and returns the user's actions.
- Only `oriath-gold` wires the three together.

## One price check

1. A Hyprland bind runs `oriath-gold check`. The command sends one message to the daemon's Unix socket
   (`$XDG_RUNTIME_DIR/oriath-gold.sock`) and exits.
2. The daemon asks the platform for the focused game window. If the game is not focused, it does nothing.
3. The platform sends the copy keys (Ctrl+C) to the game, waits for item text on the clipboard, and restores
   the previous clipboard content.
4. `og-core` parses the text into an item and builds the trade filters with their default selection.
5. The overlay shows the item and filters at once, next to the cursor's side of the game window.
6. The trade client searches (and fetches listings) under the rate limiter. Results arrive as messages to the UI.
7. The estimator turns the listings into a price, a range and a reliability label.
8. Changing a filter repeats steps 6–7. Hiding the overlay cancels requests in flight.

Rule from GGG's policy: one copy per key press, nothing read from game memory, no gameplay automation.

## Threads

- **Main thread:** the Wayland event loop and egui. Redraws only on input, a message or a frame egui asks for, never
  on a timer. A reader thread waits on the Wayland socket and wakes it *(M0)*.
- **Worker thread:** a tokio runtime for HTTP, the stash job and the price-file refresh.
- **Socket thread:** reads one request per connection; a client that sends nothing is dropped after a second.
- **Between them:** channels. A message to the UI wakes the event loop.

## Platform layer

- One trait, `Platform` (`crates/platform/src/lib.rs`), with one implementation per system.
- Hyprland backend *(M0)*:
  - game window, cursor and focus: Hyprland's IPC sockets (requests and the event stream) *(M0)*;
  - copy keys: Ctrl+C as key events through Hyprland's `send_key_state` dispatcher, over IPC *(M0)*;
  - clipboard: the data-control Wayland protocol *(M0)*;
  - overlay: a layer-shell surface on the overlay layer, our own host on egui-wgpu, keyboard focus while shown *(M0)*.
- Windows backend (after the MVP): Win32 hooks, `SendInput`, a layered always-on-top window hosted by winit.
- The game is matched by window class (`steam_app_2694490` under Proton; `POEWindowClass` on Windows), configurable.

### Review against the Windows design (M4)

- The trait's methods map one to one to Win32: `focused_game_window` (`GetForegroundWindow`, `GetClassNameW`,
  `GetWindowRect`), `cursor_position` (`GetCursorPos`), `copy_item_text` (`SendInput` and the clipboard),
  `watch_game_focus` (`SetWinEventHook` on `EVENT_SYSTEM_FOREGROUND`, on its own thread with a message loop),
  `open_url` (`ShellExecuteW`). No change needed.
- Missing for Windows: the hotkey. Hyprland's bind runs `oriath-gold check`, which reaches the daemon over a Unix
  socket; on Windows the daemon registers the key itself (`RegisterHotKey`). M6 adds a `watch_hotkey` method and keeps
  the socket for Linux only.
- The daemon drives `hyprland::Overlay` directly and owns the event loop (`recv` on a channel). winit owns the main
  thread instead and wakes through an `EventLoopProxy`. M6 extracts an overlay trait (`add_focused`,
  `add_click_through`, and per panel `show`, `hide`, `redraw`, `resize`, `is_visible`; `repaint_after` and
  `repaint_due` for all) and lets the host call the daemon's event handler; the handler itself (`Daemon::handle`)
  does not depend on the loop.
- Focus: the panel takes keyboard focus while shown, for Escape, Enter and the min/max fields. The M6 plan's "no
  activation" window would lose those; it must activate on show or on a click in the panel.
- Coordinates: `Rect` is relative to the game's output here; Win32 gives virtual-screen coordinates. Placement only
  needs both rectangles in the same space, which each backend provides.
- `watch_game_running` (M7) maps to `SetWinEventHook` on the game window's create and destroy events.

### M0 findings

- **Overlay host:** our own, on smithay-client-toolkit and egui-wgpu ([decision 29](decisions.md)), in
  `og-platform::hyprland::overlay`. It replaced `wayapp` 0.4.1, which had no GPU choice, made a GPU device per panel
  (50–100 ms), panicked on errors and needed a configure workaround.
  - one connection, reader thread and GPU device for the daemon's life, shared by its panels (the price check and
    the stash marks); hiding attaches a null buffer (unmap), showing draws once the compositor has configured the
    surface again;
  - a reader thread waits on the Wayland socket and wakes the main loop, which reads and dispatches the events; a
    lost connection ends the daemon, and its service starts it again;
  - egui gets the real time of each frame: frames come with events, not at a steady rate;
  - the low-power adapter: Intel iGPU on umbu, the only GPU on ruden. No per-machine setting;
  - a non-sRGB surface format, as egui expects;
  - first show about 145 ms, later shows 1–2 ms.
- **Focus:** the game holds the pointer while focused, so a panel without keyboard focus never sees the pointer. The
  panel takes exclusive keyboard focus while shown ([decision 25](decisions.md)); with `follow_mouse = 1` an
  `OnDemand` panel also loses focus to the window under the cursor.
- **Copy keys:** Hyprland's `send_key_state` sends Ctrl down, C down and up, then Ctrl up 10 ms later, to the game's
  window class, in one Lua `dispatch` over the IPC socket. Works while Super is held for the bind.
  - `send_shortcut` sets only the modifier state; Wine tracks modifiers from key presses, so the game saw a plain C.
  - Ctrl+C already copies the advanced mod descriptions in PoE 2. Alt is not pressed: it pins the item tooltip.
  - The game puts the text on the clipboard 17–33 ms after the keys.
- **Clipboard:** `wl-clipboard-rs` over data-control. Read the text, write a marker, press the keys, poll every 16 ms
  for up to 500 ms for text starting with `Item Class: ` or `Rarity: `, then put the old text back (or clear). Non-text
  content and text over 16 MiB are not restored.
- **Measurements on umbu** (daemon idle after a few checks):
  - idle CPU: 0 ticks in 60 s;
  - memory on the NVIDIA dGPU (wgpu's default adapter): 148 MB RSS, of which 113 MB are mapped driver libraries;
    32 MB anonymous; 75 MB in the cgroup;
  - memory on the Intel iGPU (Vulkan limited by environment): 67 MB RSS, 16 MB anonymous, 60 MB in the cgroup;
  - Super+D request to panel drawn: 28–30 ms (10 ms Ctrl release, one 16 ms clipboard poll, 1–2 ms draw); about
    200 ms for the first show after start. The time from the key to the request (Hyprland spawning
    `oriath-gold check`) is not measured.
- **GPU:** wgpu's default adapter is the NVIDIA dGPU on umbu. The host now asks for the low-power adapter (Intel):
  26 MB anonymous, 73 MB in the cgroup. The Vulkan loader still loads the NVIDIA driver and keeps `/dev/nvidia0` open,
  though the daemon renders nothing there. On umbu that changes nothing: its NVIDIA GPU has no runtime D3, and
  Hyprland, hyprpaper and Steam hold it open too. Untested on a dGPU that can power down (tabr).
- **Game window and cursor:** `j/activewindow`, `j/monitors` and `j/cursorpos` over IPC, made relative to the game's
  monitor. Super+D does nothing unless the game is the active window.
- **Focus:** the event socket (`.socket2.sock`). The panel hides on `activewindow>>` with another class, and on any
  `workspace>>`: while the panel holds keyboard focus, a workspace switch reports no window change. When the panel
  takes focus, Hyprland reports no `activewindow` change, so it does not hide itself.
- **Game closed** (M7): on `openwindow>>` and `closewindow>>` the daemon looks for the game's class in `j/clients`; the
  close event names only an address.
- **Placement:** beside the game's side panel on the cursor's side (EE2's rule; side panel = height × 370 / 600),
  a tenth of the height down. Tested in `oriath-gold`.
- **Latency:** item text 17 ms after the keys (one poll), panel drawn 1–2 ms later. The first show after start takes
  about 145 ms more for the GPU device.

## Trade site

- Endpoints: `/api/trade2/search`, `/api/trade2/fetch`, `/api/trade2/exchange`, `/api/trade2/data/*`.
- The rate limiter reads `X-Rate-Limit-*` and `Retry-After` from every response and never guesses the site's
  limits.
  - Our own budget comes on top (`budget_requests` in `budget_seconds`, 20 in 180 by default, 0 for none): every
    request counts, across endpoints and restarts, and a search needs room for its first page too
    ([decision 38](decisions.md)). A refusal logs how many requests we had sent.
  - A search waits for the limits of its listings too: without room to fetch its first page it is not sent
    ([decision 46](decisions.md)).
  - It keeps its state across price checks and across daemon restarts. Its clock follows the system's again after
    the machine slept.
  - What the site reports is untrusted: a `Retry-After` or restriction counts for a day at most, a hit count up to
    1,000.
  - A `Retry-After` that names no policy (a block at the site's edge: 600 s seen on 2026-12-28) holds back every
    request. Each 429 is logged with its rate-limit headers.
- The User-Agent names the tool, its version and the repository URL as contact.
- Requests are anonymous, but for two that the site refuses to visitors: the search of the user's own listings, since
  2026-12-30 ([decision 48](decisions.md)), and the exchange, seen on 2027-01-01 ([decision 50](decisions.md)).

### Sign-in

- `oriath-gold login`, the stash key when the marks ask for it, or the button on a price check opens `oriath-gold-login`: the site's own login page.
  It lies over the game as a layer surface, so nothing is tiled or resized.
  The window ends by itself on the account page, or with its button.
- The window keeps nothing and prints the `POESESSID` cookie into a pipe to the process that started it.
- `oriath-gold` saves it to `~/.local/state/oriath-gold/session`, plain text that only the user can read, and sends it
  only with the search of the user's own listings and with the exchange. It is never logged nor recorded.
- A session that the site refuses is deleted, and neither of the two is sent until the next sign-in.
  `oriath-gold logout` deletes it too; it does not end the session on the site.

## Data

- `data/` holds EE2's built English tables, synced by `scripts/sync-data.sh` at a pinned EE2 commit.
  - `data/PROVENANCE` records the commit and date. Never edit the tables by hand.
- The tables are embedded in the binary and parsed once at daemon start.
- Reference prices come from the price service: one JSON file per league, refreshed about every 30 minutes while the
  daemon runs. The app works without it (listings only, no estimate in divines for mixed currencies).

## Price service

- `og-prices` reads poe.ninja's PoE 2 economy API and writes the price file of one league (`--league`, the current
  softcore trade league), all prices in divines, plus `index.json`.
- It runs once and exits. On the homelab a systemd timer runs it hourly and the ingress serves the output folder.
- Only the server calls poe.ninja, as poe.ninja asks. The app never does.
- The flake exports a NixOS module for it (`nixosModules.og-prices`: league, output folder, hourly timer), consumed
  by the homelab flake like its other services.

## Testing

- The parser, filters and estimator are tested from fixtures ported with the code they cover, for the behaviour in
  scope.
- Trade-client tests replay recorded responses. **No test and no CI job contacts the trade site or poe.ninja.**
- `oriath-gold parse` (item text in, JSON out) is the headless entry point for fixtures and for bug reports.
- Views are tested through the state they are given and the actions they return.
- Every other new or changed component gets tests in the same change.
- Exempt: the M0 prototype and the platform backends. They are tested by hand against the checklist in the plan; keep
  them thin so there is little to test.
- `scripts/check.sh` runs every check locally: format check, `cargo-deny` (licenses, advisories, sources), clippy on
  all targets and features with warnings as errors, tests. There is no CI until M6 ([decision 40](decisions.md)).

## Check log

The daemon writes `~/.local/state/oriath-gold/checks.jsonl`: one JSON line per price check and per search, kept on that
machine only.

- **A check:** the time, version, league, the copied item text, the orb rates, and the item and reference price, or the
  error.
- **A search** (of the check above it): the filters as they stood, the request, the listings, and the estimate, or the
  error. A cancelled search is not logged. Sellers' account names are replaced (`seller 1`, …).
- At 10 MB it moves to `checks.old.jsonl`, replacing the one before.

To replay the last check: `jq -rs 'map(select(.event == "check")) | last | .text' checks.jsonl | oriath-gold parse`. The
same text, saved as a fixture, is the start of the test for a misparsed or mispriced item.

## Stash prices

Off unless the config has a `[stash]` table. The tab must be public and its items without a price: they are read from
the trade site, never from the game.

```toml
[stash]
account = "Name#1234"
tab = "dump"
quad = false        # 24 cells a side
folder = false      # the tab is in a folder
trash_below = "1 c" # div, ex or c
```

- **Reading** (`crates/app/src/stash.rs`, with the timing in `stash/schedule.rs` and the tab in `stash/tab.rs`): every
  30 minutes while the game is focused, and on the key when the last read is over 5 minutes old, and once more 2
  minutes after the game closes. A search returns 50 of the account's unpriced
  listings, over all public tabs: the newest first, then the oldest, then by kind until all are found (listings of the
  same time come in any order, so the first two overlap after a tab is renamed). Then only the listings not known yet
  are fetched; all of them again every 2 hours, also across restarts, to find items that moved.
- **Pricing:** newest first, one search and one or two pages each: about 80 s an item at the pace below. The price is
  meant to sell within a day: the cheapest instant buyout, without one or two sellers far below the rest,
  and 25% less when it has been up for a day ([decision 42](decisions.md)). Fewer than three sellers give a mark
  without a price, never a trash can. A price stays as long as the item does.
- **Errors:** an error stops the job for 10 minutes, longer after a block; the bar says why and counts down the
  minutes. An item whose own search failed goes behind the others, and is skipped after 3 failures until a restart
  ([decision 47](decisions.md)).
- **Modifiers** (`og-core::stash`): the smart defaults, plus every modifier of tier 1 or 2 that is no filler
  ([decision 44](decisions.md)); uniques by every roll that varies.
- **Sign-in:** the search of the account's listings needs one ([sign-in](#sign-in)). Without it the marks say so, and the
  key pressed again opens the login.
- **Limits:** the background client shares the limiter and fills 70% of every rule and of our budget
  ([decision 41](decisions.md)), and waits while 18 requests went out in the last 10 minutes
  ([decision 43](decisions.md)). It leaves 33 s for each request it sent before the next
  ([decision 49](decisions.md)).
- **Marks:** `oriath-gold stash` shows or hides them on a second layer surface that takes no key and no click. Yellow: a
  price; red with a trash can: worth less than `trash_below`; blue: not priced yet; dashed: no price, or skipped.
- **Files**, in `~/.local/state/oriath-gold/`: `stash.json` (the items and their prices) and `stash.jsonl` (every search,
  as the [check log](#check-log)).
- `oriath-gold stash --json` reads the tab once and prints it, without searching its items. It contacts the trade site.

## Testing in the game

The game runs on another machine than the one developing. `scripts/deploy.sh [host]` (default `umbu`):

1. builds the flake's `oriath-gold` package from a copy of the working tree without ignored files (uncommitted
   files count);
2. copies it with `nix copy` (the host lists the user in `nix.settings.trusted-users`);
3. links it to `~/.local/state/oriath-gold/dev` there, a GC root;
4. restarts the daemon as the transient user unit `oriath-gold-dev` (logs: `journalctl --user -u oriath-gold-dev`).

The dotfiles bind Super+D to `~/.local/state/oriath-gold/dev/bin/oriath-gold check` on every host. The daemon now
needs `~/.config/oriath-gold/config.toml` (at least `league`) on the host; `deploy.sh` does not write it.

## Installing (home-manager)

What the dotfiles add (M4; the owner makes these changes):

1. The flake as an input, and its module: `imports = [ oriath-gold.homeManagerModules.default ];`.
2. The overlay, its config and its user service (in the graphical session, restarted on failure):

   ```nix
   programs.oriath-gold = {
     enable = true;
     settings = {
       league = "Conquerors of Wraeclast";
       price_service = "https://<homelab>/prices/"; # once og-prices is deployed
     };
   };
   ```

3. The Hyprland bind, now to the package on the PATH, and a layer rule so the panel opens without the compositor's
   animation:

   ```lua
   hl.bind("SUPER + D", hl.dsp.exec_cmd("oriath-gold check"))
   hl.bind("SUPER + F", hl.dsp.exec_cmd("oriath-gold stash"))
   hl.layer_rule({ match = { namespace = "^oriath-gold$" }, no_anim = true })
   ```

4. Keep EE2 installed as a fallback until M4's exit (a week of play with this tool only).
5. Stop the dev daemon from `deploy.sh` once the service runs: `systemctl --user stop oriath-gold-dev`.

## Provenance

The project is AGPL-3.0-only and contains ported code under two licenses.

- Every ported file starts with a header naming its origin:
  `// Ported from <project> <path> @ <short commit> (<license>).`
- MIT sources: Awakened PoE Trade and EE2. Their notice is kept in `LICENSES/MIT.txt`.
- AGPL sources: Kalandra. Take only what [port-scope](port-scope.md) lists (decisions 5 and 26).
- Synced data keeps its origin in `data/PROVENANCE`.
- Pinned references: EE2 `a025aebee21c7cda8076186806df482bba791204`, Kalandra
  `32381f70069ef7021dad83526360d75bbadbcad9` (stash prices: `584d817`). Update the pins here when
  porting from a newer commit.
- Ports are redesigned, not translated ([porting process](plan.md#porting-process)). The header still applies: the
  code remains derived from its source.

### Differences from upstream

Deliberate differences per ported unit: features dropped, bugs not carried over, behaviour changed. A later port
from a newer upstream commit starts by reading this list.

**Game data** (`og-core::data`, from EE2 `renderer/src/assets/data/`; [design](ports/m1-data-and-parser.md)):

- Parsed once at start into maps; EE2 keeps the ndjson text and parses a line per lookup through hash index files.
- Only the fields the parser uses are read; categories are an enum (unknown ones read as `Unknown`, which a test
  rejects).
- A match string or ref in two records, or a unique whose records are not next to each other, fails the load.
- Rune effects: `TowerShield` applies to tower shields (the data's "Shield"); categories no item has (`Claw`) are
  dropped. EE2 matches neither.
- Not ported: the variant pick by `disc` (no record has it; a test guards), rune tables grouped by name, language
  loading, name iterators, drop table, patrons, the index builder.
- Trade-site lists (`TradeData`): built from the API bodies by a pure function; EE2 fetches and refreshes them inside
  its data layer. Stat groups are kept as the site's strings.

**Parser** (`og-core::parser`, from EE2 `renderer/src/parser/`; [design](ports/m1-data-and-parser.md)):

- Text over 32 KiB or 400 lines is refused (`ParseError::TooLarge`); EE2 has no limit.
- Errors are a typed `ParseError`; EE2 maps every failure, bugs included, to one "parse error". No language detector:
  non-English text is `NotAnItem`.
- A requirements line the pattern does not match leaves requirements unknown instead of failing the parse.
- Magic names over 16 words are not split into word runs.
- A unique whose base matches none of its records keeps the first record; EE2 then indexes an empty list.
- Stat lines are joined in runs of at most the longest matcher (4 lines today, or the longest trade-site stat text);
  EE2 tries every run of a section.
- A `{ … }` info line the pattern does not match leaves the modifier with only its suffix type; EE2 fails the parse.
  An increase part that is not `N% Increased` is ignored; EE2 throws.
- Numbers and ranges in stat lines are found by a hand-written scan (the pattern needs lookbehind); range bounds are
  read as plain decimals, where EE2's `Number()` also takes hex and `Infinity`.
- Stat sums refer to their sources by index (modifier, stat) instead of holding them.
- Quality outside the armour, weapon and gem sections is read by its own step from the first remaining section
  with a quality line. EE2 reads it as a side effect of the flask step, which tests a string for truthiness and so
  runs on every section; the last quality line wins there.
- Catalyst kinds come from a constant table that a test checks against the data; EE2 finds catalysts by substring
  search on the raw JSON.
- A property value that does not parse leaves the field empty; EE2 stores `NaN`. Negative waystone values read as empty
  (unsigned).
- Area level is read for Expedition Logbooks only; EE2 also checks the PoE 1 Chronicle of Atzoatl, Mirrored Tablet
  and Forbidden Tome.
- A logbook's faction line only marks an area section; EE2 adds it as a modifier and then removes it.
- Runes are identified only for 12 rune stats or fewer (the search tries every subset); EE2 has no limit.
- A rune's effects count only on the item's own category, and each line of a rune has its own values; the data gives
  every line the values of all the rune's lines, which EE2 searches as they are. EE2 so never finds a Mind rune (nine
  effects share its mana stat, one over the search's limit of eight options) and takes a rune for another that
  lists the same number on any line.
- A rune with several lines, socketed more than once, is found as that many of it; EE2 finds one rune per line.
  Equal values are one option of the value search.
- The rune value search returns nothing when no sum fits. A branch past the depth limit (7 runes) fails on its own;
  in EE2 it returns an empty list, which beats every real result and empties the whole search. Repeated options are
  tried once.
- A rune stat without a rune trade id, or a value no rune matches, is skipped; EE2 throws.
- A mirrored or sanctified item gets no sockets beyond those it has, with or without a sockets line: those flags are
  read before the sockets. EE2 reads them after, and counts the sockets currency could add unless the item is
  corrupted.
- `trivial-merge` groups merge trade ids into a copy of the stat; EE2 merges into the shared data stat, so its ids
  pile up across parses.
- Magic names test the trade site's item list for a run of words; EE2 builds a stand-in record with a fake
  category to pass the same check.
- Weapon damage with four parts (`1-2-3-4`) reads the first part, where EE2 averages them; a decimal like `1.2.3`
  reads as empty, where EE2's `parseFloat` reads 1.2. No game line has either.
- Sockets hold the rune's ref name and whether it is bound to the socket; EE2 builds item-editor entries. Filling
  empty sockets with runes saved in the settings is not ported.
- Not ported: eldritch implicits, `(scourge)` lines, the item editor's `(added rune)` modifiers, the Spanish second
  type group of the info line, and the resolver's unused roll argument.
- A waystone's properties are read from the trade site's copy too, which starts with the revives (Kalandra; owner,
  2026-12-27); EE2 needs the `Monster Level:` line first.
- Not ported: PoE 1 steps (influences, synthesised, talisman tier, heist, Atzoatl, Mirrored Tablet, coffin, sentinel,
  blight, metamorph, beasts, divination cards, voidstones), the corpse level, performance marks.
- Not ported: the steps that only take a section out (a caster weapon's quality, flask charges, jewellery quality,
  charm slots, spirit, a jewel's radius). No later step reads those sections; their quality is read by its own step.
- EE2's fixtures carry wrong expected values EE2 never checks; the Rust tests list them
  (`UPSTREAM_FIXTURE_ERRORS` in `parser.rs`).

Filters (M2):

- Filters carry typed targets: trade stat ids, or an internal id (`InternalId`) for item properties, empty slots and
  magic rarity; EE2 puts fake ids like `item.armour` among the trade ids and finds them by position or string.
- Hide reasons are an enum the panel words; EE2 stores i18n keys (two without their `filters.` prefix) and a
  `"dont_hide_me"` sentinel.
- Each item flag (corrupted, twice corrupted, mirrored, sanctified, fractured) is a tri-state in query terms; EE2
  encodes them as presence plus `disabled` and decodes them in the query.
- Trade options (league, listing type, collapse) are not in the presets; the query takes them.
- `dp` is an enum in the data (`Decimals`): crit's two places drive rounding and the range; EE2 smuggles `2` through
  a boolean.
- Property filters are built directly over the shared range rule; EE2 makes a fake stat, modifier and source.
- A stat source without a roll is left out of pseudo totals and adds nothing to a property; EE2 asserts it exists.
- Non-finite property rolls (a −100% increase) drop the filter; EE2 sends `NaN` as `null`.
- Elemental and physical DPS count as a low share when the weapon has no DPS; EE2 divides by zero and, since
  comparisons with `NaN` are false, turns them on.
- Empty modifier counts stop at 0. The slots a stat adds or takes count from the item's stats, a rune's included;
  EE2 reads them from the filters built so far, which the exact presets build without the runes.
- Rolls and ranges are rounded from the decimal value they stand for: 1.15 stays 1.15, and a roll at its own decimal
  places is its own bound. EE2 rounds the binary product, so 1.15 becomes 1.14 and an exact 1, rounded up, 2 (owner,
  2026-12-28).
- Choosing one element for the elemental DPS searches from that element's own DPS; EE2 keeps the minimum of all
  elements together (owner, 2026-12-28).
- Physical DPS under 67% of the total is off but shown, and hidden only under 15%, as elemental DPS; EE2 hides it
  under 67%.
- Reload time counts `#% increased Reload speed` (Kalandra's fix).
- The tablet uses total counts Vaal Beacons too (Kalandra adds it).
- Defences start on without EE2's always-true `isSingleAttrArmour`; spirit is labelled `Spirit: #`, not `#%`.
- Uniques with `fixedStats: []` mark every explicit a variant, as in EE2 (an empty list is truthy there).
- Not ported: the uncut gem filters and the logbook preset (unreachable upstream), the item editor, goodness,
  `defaultAllSelected`, the stack filter option, the previous item's currency, PoE 1 kinds and tags, ring
  anointments, talisman tiers, base percentile, `metaNotFilter`, the `percent-merge` and `flag-merge` hints.
- EE2's `filterPseudoSources` tests (a private helper, through mocks) are not ported; its three tautological
  missing-fractured tests are ported with real assertions.
- Smart defaults (Kalandra's value filters) are a config key; Kalandra ties them to its price estimate.
- The base resistance total reuses the pseudo totals of the whole item; Kalandra does the same through its context.
- The flask rule that searches charge recovery without "reduced effect" is not ported: neither stat is in PoE 2.
- Gems: no Awakened, Empower/Enlighten/Enhance, transfigured or gem-socket rules (PoE 1). A gem's corruption is
  set from the item, since gems have no rarity the shared flags read.
- Waystones follow Kalandra's flow (owner, 2026-12-27): the default preset (not exact-only), the properties with the
  item properties, the bonus switch in the value filters. The 8-modifier filter is EE2's, added after the value
  filters (first in the list) so the waystone rule that turns off pseudo filters leaves it on.
- Waystone property filters have no gold: the parser reads no gold line.
- Trials: the query reads the trial's name from the search's base type to turn points into an area level; EE2 reads
  the item. Ultimatum hint ids checked against the site's filter list (2026-12-27).
- Trial filters (and the exact preset) go by the parsed trial, not the Currency category: an Inscribed Ultimatum is
  magic, so EE2 never reaches them for one.
- A logbook has a trade tag, so it is priced on the exchange as in EE2; its area level filter is shown but only a
  search (a stat filter turned on) sends it.
- Item level makes no crafting base of a kind without an item level cap (waystones, jewels, tablets), as Kalandra
  fixed it; EE2's cap of 1 makes every item level count, giving rare waystones and rare jewels a Base item preset
  (owner, 2026-12-27).

Query and search (M2):

- The request is typed; a value that is not a finite number fails the query instead of being sent as `null`.
- Search pages: the first, the second only when the first gives fewer than 5 rows, and more on request
  ([decision 37](decisions.md)); EE2 fetches two at once and goes on while it has fewer than 10 rows. A page that
  would wait more than 1.5 s for the rate limits is refused; EE2 queues it.
- A filter whose stat has no trade id for its type is shown but left out of the search (logged at debug); EE2 reads
  `tradeId[0]` of an empty list and throws.
- A second page that fails for any reason leaves the first standing; a listing that does not read is left out of its
  page. A search or exchange id with unexpected characters is an error.
- A radius jewel's ring stat without a roll range is searched as `id|option`; EE2 asserts the range and throws.
- Trarthan Cannon gets no relaxed search; EE2's relaxed search for it names the same base, so the request is the same.
- The attribute rule that hides the smallest total skips a top total of 0; EE2 divides by it.
- Anointment oils decode only as exactly three; every anointment in the data has three (a test checks).
- The flask rule hides every enchant; EE2 first checks for a PoE 1 enkindling stat that PoE 2 data lacks.
- One non-finite weapon roll (a −100% increase) drops all three DPS filters, which share it.
- Slot counts from item text are capped at 65,535; huge item levels compare without overflow.
- Reload time's range runs from the shortest to the longest time its modifiers allow, and its search starts above the
  item's own time; EE2 and Kalandra invert the range, so their search starts at the item's own time (owner,
  2026-12-27).
- Mageblood: each Legacy kind is sent once; EE2 adds the Legacies to the `and` group twice. A count group with no
  entries (no kind checked, three duplicates) is left out. The duplicates filter only exists on a Mageblood's
  preset, so the builder does not check the item's name as EE2 does; Kalandra's test of that check is not ported.
- Kalandra's "no unique presets for a unique without them" case becomes "other uniques get the default preset": the
  Rust presets have no separate unique entry point.
- Waystone properties are sent with min and max (Kalandra); EE2 sends min only. Waystones search category
  `map.waystone` (checked on the site, 2026-12-27); EE2 sends `map` for its `Map` category.
- Kalandra's property-filter test of the crossbow's reload time expects 0.93, the item's own time; the Rust test
  expects 0.94 (the reload range above).

Exchange (M2):

- One exchange request per check, paid in the core currencies other than the item; EE2 asks again lazily for a
  currency tab with too few offers. Totals per currency are EE2's best guess.
- Exchange listings keep the site's order (EE2's object order); ties in price stay in that order.
- Not ported: the search-kind rule for waystones and divination cards with a stack filter (no waystone has a trade
  tag in PoE 2 data; divination cards are PoE 1).

Prices (M3):

- The price file is parsed once into an index; Kalandra searches its text on every lookup. A file not in divines or
  without a usable rate is refused whole; lines without a finite price above 0 are left out.
- The category table is compiled in (`og-core::prices::CATEGORIES`), shared by the service and the app; Kalandra
  downloads `namespaceMap.json` and checks its schema version.
- League file names refuse an empty name and `index`, as the service does; Kalandra's client does not.
- Every unique is looked up by its base as the variant, flasks and relics too (EE2 gives flasks none and relics
  `Relic`, which the file never holds). EE2's lookup branches for waystones, non-unique equipment and Filled Coffin
  are dropped: the file has no such lines.
- The price service URL is a config key, an https folder without a query; Kalandra hard-codes its host.
- Of two lines with one name, the first with a usable price wins; Kalandra's text search takes the first line,
  priced or not.
- A run whose file the app would refuse (no usable rate, not in divines), or without one currency price, fails and
  last hour's file stays; Kalandra writes it.
- The price service prices one league (`--league`) and runs once (decision 33): no league list, schedule loop,
  ETag cache, last-good-copy fallback, history, or count of 5xx in a row. Any failed request, a 429 included, fails
  the run (non-zero exit) and last hour's file stays; `Retry-After` is only logged, and the hourly timer is the wait.
- poe.ninja responses go through `og-core`'s transport: body cap, no redirects, https only. Lines are typed: a
  field of the wrong type becomes empty instead of being copied; a non-finite result fails the run. The file keeps
  Kalandra's fields but not its key order or number forms (no text-search contract: our client parses JSON).
- `index.json` writes `generatedAt` in UTC ending in `Z`; `--league` and `--output` are required flags instead of
  environment variables; the User-Agent is fixed.
- The app keeps the price file on disk (Kalandra keeps it in memory), downloaded again when 31 minutes old; a failed
  download keeps the cached copy at any age, and `check --json` shows its age. A copy dated in the future counts
  as stale. Kalandra's 4-minute retry tick and
  its 20-minute interest window wait for the daemon (M4).
- Estimate: a listing counts only with a finite price above 0 in divines (Kalandra lets a NaN through); the caller
  passes the time and the match count (Kalandra defaults them); raw listings are used, not grouped rows (the same
  result); the user's own listings are not left out (no account name in the config); listing times are read by a
  strict parser of the site's one format; every ask weighs the same when every age is 0 (Kalandra's weights are all
  0 then, which gives the second cheapest). No estimate for exchange offers or stackables, as Kalandra.

Stash prices (M7, from Kalandra `app/renderer/src/web/stash-prices/`):

- The marks go where the config says the grid is; Kalandra finds the open tab in a screenshot, and hides the marks when
  the tab changes.
- Uniques, tablets and waystones are searched, uniques by every roll that varies; Kalandra takes the price file's price.
- Requests are paced by our limiter at 70% of every limit; of their searches, only the account search is signed in.
- Prices are kept on disk for as long as the item stays in the tab.
- Modifiers of tier 1 or 2 are searched besides the value filters, unless they are filler.
- An item's price is the cheapest credible instant buyout; Kalandra shows its estimate.
- Listings that the newest and the oldest search both miss are searched by kind.
