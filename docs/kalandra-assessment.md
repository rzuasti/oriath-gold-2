# Kalandra: review, pricing model, and a Rust overlay assessment

Date: 2026-12-25
Subject: [Kalandra](https://github.com/davidcristian/Kalandra) v0.27.2 (commit `32381f70`) as a replacement for
[Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2) v1.0.104

---

## 1. Security, telemetry and stability review

### Verdict

- No telemetry and nothing malicious found.
- Security hardening is better than EE2's.
- The real risk is maturity and stability, not security.

### Project profile

| Item | Value |
| --- | --- |
| Lineage | Awakened PoE Trade (SnosMe) → Exiled Exchange 2 (Kvan7) → Kalandra |
| Forked | 2026-10-18 |
| Changes since the fork | 771 commits by davidcristian; 594 files, +92k/−44k lines |
| Maintainers | 1 (developed with AI agents, see `AGENTS.md`) |
| Popularity | 21 stars, 1 fork, 4 open issues |
| License | AGPL-3.0 (inherited APT/EE2 code stays MIT) |
| Upstream EE2 | Still active: v1.0.104 on 2026-12-18, 1.4k stars |

### Telemetry and network

- **No analytics or crash reporting** in either the main process or the UI.
  - The only telemetry-looking package, `@opentelemetry/api`, is an optional peer of vitest, a test tool. It isn't
    shipped.
- **The UI cannot reach the internet directly.** Its content security policy only allows `connect-src 'self'`, which
  is the local server.
  - Images may also load from `web.poecdn.com`, for item icons.
- **All outbound traffic goes through a fixed proxy list** in `main/src/proxy.ts`:
  - the official trade sites (`*.pathofexile.com`, `pathofexile.tw`, `poe.kakaogames.com`), which get your session
    cookies;
  - `kalandra.ashoal.com`, the developer's own price server, which gets no cookies.
- **Exposure to the price server:**
  - it sees your IP, the Electron user-agent and the league you play;
  - it is polled about every 31 minutes while you use the app (`renderer/src/web/background/Prices.ts`);
  - this replaces EE2's equivalent server, `api.exiledexchange2.dev`, so the trust model is the same.
- **Auto-updater:** checks GitHub releases every 16 hours.
  - `--no-updates` only stops the download; the check still runs.
  - Under the Nix wrapper (`appimageTools.wrapType2`) applying an update fails because `APPIMAGE` isn't set, which is
    harmless.

### Security controls

- **Local server:**
  - listens on `127.0.0.1` with a random port;
  - checks Host and Origin, which blocks DNS rebinding (`main/src/request-origin.ts`);
  - WebSocket messages that claim to come from the overlay are rejected when they don't.
- **File handling:**
  - path traversal is blocked (`main/src/served-file.ts`);
  - uploads are capped at 16 MB and restricted to image extensions;
  - CSV export names are validated.
- **Electron:**
  - `app.enableSandbox()` is on;
  - embedded `<webview>`s have their preload stripped, `nodeIntegration` off and `contextIsolation` on, and may only
    open official trade-site URLs;
  - no `v-html`, `eval` or `new Function` anywhere in the UI.
- **Settings import:** reads EE2's `config.json` and copies its images; it never changes EE2's files.
- **Release pipeline:**
  - GitHub Actions are pinned to exact commit SHAs, with `persist-credentials: false`;
  - dependencies install with `npm ci` from lockfiles;
  - install scripts are allowed for a fixed list of packages only.
- **Release integrity:** the hash in the v0.27.2 `latest-linux.yml` matches the hash the CI run printed (run
  `51860250425`). The AppImage itself was not re-hashed.
- **Windows-only features are disabled on Linux in code:**
  - PowerShell helpers for OCR and cursor moving;
  - screen capture and button-shield windows.

### Stability and performance

- **Very high churn:**
  - bursts of around 100 commits a day;
  - five releases on 2026-12-25 alone, two of them pre-releases;
  - expect regressions.
- **Open issues include:**
  - "Stash Price Check Not Working";
  - "Image strip not working [WINDOWS]";
  - EE2 settings not detected.
- **Stash prices (opt-in, off by default):**
  - runs trade searches in the background;
  - follows the rate limits the trade site sends and pauses while a price check is open;
  - the default budget of 400 searches per 6 hours uses most of the site's 600-per-IP limit; lower it if you enable
    the feature.
- **Linux limitation:** stash and Expedition overlay marks need screen capture, which only works on Windows. On Linux
  only the background pricing runs.
- **Runtime cost** is otherwise similar to EE2's.

### Packaging notes, if adopted

- Reuse `derivations/mk-poe-trade-app.nix` with `pname = "kalandra"`.
- Check that the AppImage contains `kalandra.desktop`.
- Pin to a release that has been out for at least a week, not the latest.

---

## 2. How items are priced

### Shared by EE2 and Kalandra (inherited from APT)

1. **Reference price from poe.ninja**
   - Covers currency, uniques, gems and similar.
   - The app downloads a price file and looks up your item by name.
   - EE2's file comes from `api.exiledexchange2.dev/proxy/<league>/overviewData.json`.
   - Kalandra's comes from `kalandra.ashoal.com/prices/<league>.json`, rebuilt hourly from poe.ninja with all prices
     in divines.
   - Rare, magic and normal items have no reference price.
2. **Live trade search**
   - The app parses the copied item text and builds a trade query with stat filters pre-ticked.
   - It shows the 20 cheapest listings, or up to 100 when sellers list many copies.
   - Stackable items use the bulk exchange.
   - **EE2 stops here:** the user reads the listings and picks a price.

### Kalandra's "Estimated value" (experimental, on by default)

Source: `renderer/src/web/price-check/trade/suggested-price.ts` (180 lines). It sends no extra requests; it reuses the
listings already returned.

1. Converts each listing to divines using the price file's exchange rates. Drops your own listings and any currency
   without a known rate.
2. Counts each seller once, at their cheapest listing.
3. Drops likely price-fixing: a listing you can't buy at once that asks under 40% of the median. Instant-buyout
   listings always count.
4. Weights each seller by listing age, `age / (age + median age)`.
   - Fresh, cheap listings count little.
   - A listing that has stayed up for a day signals that nobody paid that price.
5. Reports a price and a range from the weighted price distribution:
   - estimate: the 25% point;
   - range: from the 10% point (quick sale) to the 50% point (if you can wait).
6. Labels the reliability:

| Reliability | Conditions |
| --- | --- |
| High | ≥ 15 sellers, top of the range ≤ 1.25 × bottom, ≤ 1000 matched listings |
| Medium | ≥ 8 sellers, top of the range ≤ 3 × bottom |
| Low | ≥ 3 sellers |
| None | < 3 sellers ("too few listings") |

**Smarter default filters:**

- **Rares:** ticks only the stats that drive price (skill levels, crit, spell and elemental damage, attack/cast speed,
  spirit, rarity, …). If none apply, it ticks the tier-1 mods.
- **Magic items at item level 79+:** treated as crafting bases, so it adds "Rarity: Magic".
- **Waystones:** searched by their bonuses rather than their modifiers.
- **Auto-search:** rares and magic items are now searched automatically, so it makes more trade requests than EE2.

**Documented limits:**

- Listings are asking prices, not sales.
- Only the 20–100 cheapest listings are seen.
- Results depend heavily on which filters are on.
- The author's simulation put the error at about 20–35% with 20 listings, biased high with fewer than 6 sellers.

---

## 3. Feasibility: a Rust overlay for Windows and Linux

### Bottom line

It's feasible. The UI framework is not the hard part. The effort sits in three places:

1. **Platform plumbing:** overlay windowing, global hotkeys, sending keys to the game, and game window tracking, each
   done separately on Windows, X11 and Wayland.
2. **The item parser and stat data**, which need ongoing upkeep every patch and league.
3. **Trade-site access** (Cloudflare checks and sign-in) without an embedded browser.

For scale, Kalandra is about 44k lines of TypeScript:

| Area | Lines |
| --- | --- |
| UI (`renderer/src`) | 39k |
| Price check, part of the UI | 13.7k |
| Parser, part of the UI | 3.8k |
| Main process (`main/src`) | 4.8k |

### UI framework

**Recommendation: winit + egui (wgpu) by default. Use GPUI only if a prototype proves the overlay primitives below.**

| Option | Assessment |
| --- | --- |
| GPUI | Polished rendering, Windows (DX11) and Linux support. The API changes with Zed's releases and the docs are thin. Click-through windows, input regions and Wayland layer-shell are unconfirmed. |
| winit + egui | winit already has transparency, `set_cursor_hittest(false)`, always-on-top and X11 override-redirect. Existing overlay crates. Immediate mode suits a small popup that redraws on each hotkey press. |
| Iced / Slint | Reasonable middle ground. |
| Tauri / wry | A webview again; gives up most of the gain. Fine only as a sign-in helper. |

Keep the UI layer thin so it can be swapped.

### Architecture

- **`core`:** item text parser, stat matching, trade API client, rate limiter, price estimator, data loading.
  - No platform code.
  - Ships with a headless command-line tool (clipboard text in, price as JSON out) for tests.
- **`platform`:** one implementation each for Windows, X11 and Hyprland/wlroots.
  - Covers game window tracking, hotkeys, key injection, clipboard and window placement.
- **`ui`:** the overlay windows only.

### Platform considerations

**Windows** (well-trodden path):

- `SetWinEventHook` to follow the game window (class `POEWindowClass`).
- `RegisterHotKey` or a low-level keyboard hook, plus `SendInput` to send Ctrl+Alt+C to the game.
- A layered window that stays on top and doesn't take focus, with clicks passing through.
- Focus-stealing restrictions need the same workarounds APT/EE2 use.
- The game must run in windowed fullscreen; exclusive fullscreen breaks overlays.

**Linux, portable path (X11/XWayland):**

- This is what APT and EE2 do today, hence `--ozone-platform=x11` in `mk-poe-trade-app.nix`.
- XGrabKey for hotkeys and XTest to send keys.
- Override-redirect or `_NET_WM_STATE_ABOVE`, plus an XShape input region for click-through.
- Works because PoE2 under Proton runs on XWayland.

**Linux, Hyprland-native path (cleanest for this setup):**

- A Hyprland `bind` calls the tool over a socket. Global hotkeys are declared in the dotfiles.
- The tool sends the copy keys to the game:
  `hyprctl dispatch sendshortcut CTRL ALT, C, class:steam_app_2694490`.
- It reads the clipboard through the Wayland data-control protocol (`arboard` / `wl-clipboard-rs`).
- The overlay is a layer-shell surface on the overlay layer that takes keyboard input only when needed.
- Doesn't work on GNOME Wayland, which has neither layer-shell nor global hotkeys.

**Clipboard (all platforms):**

- Wait for the game's copy to land, then restore what was there before.
- Kalandra's source mentions a Proton 10 clipboard bug (`main/src/shortcuts/HostClipboard.ts`).

### Trade site and data

- **Trade API:**
  - it's the unofficial `/api/trade2/search` + `/api/trade2/fetch` interface;
  - parse the `X-Rate-Limit-*` headers and follow them strictly;
  - send a User-Agent that identifies the tool and a contact.
- **Cloudflare / sign-in:**
  - Kalandra passes the bot check and signs in through an embedded browser view;
  - natively, either use a small wry webview only for that, or have the user paste their `POESESSID` cookie;
  - this is fragile.
- **Market prices:**
  - poe.ninja asks apps not to call its API from every player's machine;
  - options are your own small backend (Kalandra's `priceService/` is about 300 lines of Python run with Docker
    Compose), poe2scout, or depending on a third-party mirror.
- **Game data:**
  - item and stat data for 9 languages;
  - the trade site's stat IDs and mod tiers need refreshing every patch and league;
  - this upkeep is what kills hobby forks. Starting English-only cuts it a lot.

### What a Rust rewrite actually improves

| Area | Impact |
| --- | --- |
| Memory | Electron uses about 300–500 MB; a native overlay would plausibly use 30–80 MB |
| Idle CPU, startup, overlay show latency | Clearly better |
| Price check latency | Little change: the trade site's network round-trips and rate limits dominate |
| Trusted surface | No Electron, no local HTTP server, no WebSocket bridge between processes, much smaller dependency tree |

### Other key items

- **Licensing:**
  - Kalandra is AGPL-3.0; porting its code makes the project AGPL;
  - APT and EE2 are MIT, so port the parser and filter logic from EE2;
  - re-implement the estimator from Kalandra's published description (section 2).
- **GGG's rules:**
  - reading the clipboard with one copy per keypress is the accepted model;
  - never read game memory or automate gameplay;
  - treat screen reading as a grey area and do it last.
- **Screen capture (later phase):**
  - Windows Graphics Capture on Windows;
  - xdg-desktop-portal ScreenCast + PipeWire on Wayland (permission prompt, restore tokens);
  - OCR with Windows.Media.Ocr, or `ocrs`/tesseract on Linux.
- **Distribution:**
  - a Nix flake on Linux is straightforward;
  - Windows builds need code signing to avoid SmartScreen warnings;
  - auto-update is optional.

### Suggested plan

1. **Prototype, about 1 week:** on Hyprland and Windows, a hotkey shows the overlay, sends the copy keys, reads the
   clipboard and displays the raw item text. This settles the UI framework choice.
2. **Core:** parser and trade client, tested headless against EE2's test cases.
3. **MVP:** English only; price check for currency, uniques and rares; listings plus the estimate.
4. **Later:** more languages, widgets, stash pricing, screen reading.

### Effort estimate

- MVP: about 8–15k lines of Rust, roughly 2–4 months part-time for one experienced developer.
- After that: a data refresh every patch and league, indefinitely.
