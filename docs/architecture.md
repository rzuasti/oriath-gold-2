# Architecture

Target design. Parts marked *(M0)* are settled by the prototype; see [plan](plan.md).

## Crates

| Crate | Folder | Role | May depend on |
| --- | --- | --- | --- |
| `og-core` | `crates/core` | Item parser, game data, trade filters, trade client, rate limiter, reference prices, estimator | Nothing in this workspace |
| `og-platform` | `crates/platform` | Game window tracking, copy keys, clipboard, the overlay surface that hosts egui | egui (as a host only) |
| `og-ui` | `crates/ui` | egui views | `og-core` |
| `oriath-gold` | `crates/app` | The binary: daemon, socket commands, headless commands | All of the above |
| `og-prices` | `crates/prices` | Price service for the homelab | Nothing in this workspace |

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

- **Main thread:** the Wayland event loop and egui. Redraws only on input or on a message, never on a timer.
- **Worker thread:** a tokio runtime for HTTP, the socket listener and the price-file refresh.
- **Between them:** channels. A message to the UI wakes the event loop.

## Platform layer

- One trait, `Platform` (`crates/platform/src/lib.rs`), with one implementation per system.
- Hyprland backend *(M0)*:
  - game window and cursor: Hyprland's IPC sockets (requests and the event stream);
  - copy keys: Ctrl+C as key events through Hyprland's `send_key_state` dispatcher, over IPC *(M0)*;
  - clipboard: the data-control Wayland protocol;
  - overlay: a layer-shell surface on the overlay layer, keyboard focus on demand.
- Windows backend (after the MVP): Win32 hooks, `SendInput`, a layered always-on-top window hosted by winit.
- The game is matched by window class (`steam_app_2694490` under Proton; `POEWindowClass` on Windows), configurable.

### M0 findings

- **Overlay host:** `wayapp` 0.4.1 (MIT, about 2.8k lines) shows an egui panel on the overlay layer over PoE 2 in
  windowed-fullscreen and fullscreen. Gaps:
  - no GPU choice: wgpu's default adapter, no power preference (matters on hybrid-graphics laptops);
  - a new wgpu instance and device per panel: 50–100 ms. Worked around by keeping one panel: hiding attaches a null
    buffer (unmap), showing replays the configure Hyprland sends on unmap. Requests are flushed by hand after both;
  - panics instead of errors when Wayland, a global or an adapter is missing;
  - egui warns about the sRGB framebuffer (colours may be slightly off);
  - built on egui 0.37, one release behind.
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
  content is not restored yet.
- **Latency:** item text 17 ms after the keys (one poll), panel drawn about 1 ms later. The first show after start
  takes about 100 ms more for the GPU device.

## Trade site

- Endpoints: `/api/trade2/search`, `/api/trade2/fetch`, `/api/trade2/exchange`, `/api/trade2/data/*`.
- The rate limiter reads `X-Rate-Limit-*` and `Retry-After` from every response and never guesses limits.
  - It keeps its state across price checks and across daemon restarts.
- The User-Agent names the tool, its version and the repository URL as contact.
- No sign-in in the MVP.

## Data

- `data/` holds EE2's built English tables, synced by `scripts/sync-data.sh` at a pinned EE2 commit.
  - `data/PROVENANCE` records the commit and date. Never edit the tables by hand.
- The tables are embedded in the binary and parsed once at daemon start.
- Reference prices come from the price service: one JSON file per league, refreshed about every 30 minutes while the
  daemon runs. The app works without it (listings only, no estimate in divines for mixed currencies).

## Price service

- `og-prices` reads poe.ninja's PoE 2 economy API and writes one price file per league, all prices in divines.
- It runs once and exits. On the homelab a systemd timer runs it hourly and the ingress serves the output folder.
- Only the server calls poe.ninja, as poe.ninja asks. The app never does.
- The flake exports a NixOS module for it, consumed by the homelab flake like its other services.

## Testing

- The parser, filters and estimator are tested from fixtures ported with the code they cover, for the behaviour in
  scope.
- Trade-client tests replay recorded responses. **No test and no CI job contacts the trade site or poe.ninja.**
- `oriath-gold parse` (item text in, JSON out) is the headless entry point for fixtures and for bug reports.
- Views are tested through the state they are given and the actions they return.
- Every other new or changed component gets tests in the same change.
- Exempt: the M0 prototype and the platform backends. They are tested by hand against the checklist in the plan; keep
  them thin so there is little to test.
- `scripts/check.sh` runs every check locally: format check, clippy on all targets and features with warnings as
  errors, tests. There is no CI for now ([decision 21](decisions.md)).

## Testing in the game

The game runs on another machine than the one developing. `scripts/deploy.sh [host]` (default `umbu`):

1. builds the flake's `oriath-gold` package from the working tree (`path:`, so uncommitted files count);
2. copies it with `nix copy` (the host lists the user in `nix.settings.trusted-users`);
3. links it to `~/.local/state/oriath-gold/dev` there, a GC root;
4. restarts the daemon as the transient user unit `oriath-gold-dev` (logs: `journalctl --user -u oriath-gold-dev`).

The dotfiles bind Super+D to `~/.local/state/oriath-gold/dev/bin/oriath-gold check` on every host. M4 replaces this
with a package and a user service.

## Provenance

The project is AGPL-3.0-only and contains ported code under two licenses.

- Every ported file starts with a header naming its origin:
  `// Ported from <project> <path> @ <short commit> (<license>).`
- MIT sources: Awakened PoE Trade and EE2. Their notice is kept in `LICENSES/MIT.txt`.
- AGPL sources: Kalandra. Take only what [port-scope](port-scope.md) lists (decisions 5 and 26).
- Synced data keeps its origin in `data/PROVENANCE`.
- Pinned references: EE2 `a025aebee21c7cda8076186806df482bba791204`, Kalandra
  `32381f70069ef7021dad83526360d75bbadbcad9`. Update the pins here when porting from a newer commit.
- Ports are redesigned, not translated ([porting process](plan.md#porting-process)). The header still applies: the
  code remains derived from its source.

### Differences from upstream

Deliberate differences per ported unit: features dropped, bugs not carried over, behaviour changed. A later port
from a newer upstream commit starts by reading this list.

None yet.
