# Assessment of the Rust overlay proposal

Date: 2026-12-25

Reviews section 3 of [`kalandra-assessment.md`](kalandra-assessment.md) (the proposal this project implements) against
the upstream code, the live trade site and the target machine.

## Verdict

- The proposal holds: the project is feasible and the architecture (core / platform / UI) is right.
- Two of its three "hard parts" are smaller than stated, and one new one appears:
  - **Trade-site access is easier.** Search works without sign-in from a plain HTTP client.
  - **Data upkeep is smaller** when the data is synced from Exiled Exchange 2 (EE2) instead of rebuilt.
  - **Wayland input is harder.** The proposal's default UI stack cannot make the overlay surface, and Wayland gives no
    way to watch keys or the mouse globally, so hotkeys and hide-on-move need a different design than EE2's.
- The riskiest unknowns are all in the Hyprland platform layer. Milestone 0 exists to retire them before any porting.

## What was checked

| Claim or question | Result |
| --- | --- |
| winit can make the overlay window | **No.** winit has no layer-shell API (feature request [#2582](https://github.com/rust-windowing/winit/issues/2582)). A layer-shell surface on the overlay layer is what sits above a fullscreen game on Hyprland. |
| egui can run on a layer-shell surface | Yes, without winit: smithay-client-toolkit 0.21 has a layer-shell module, and the `wayapp` crate (0.4.1) already pairs it with egui and wgpu. |
| GPUI lacks layer-shell | Outdated: upstream GPUI has `WindowKind::LayerShell`. Not chosen (see [decisions](decisions.md)). |
| Trade search needs sign-in or a browser | **No, as of today.** `POST /api/trade2/search/poe2/Standard` from curl, no cookies: HTTP 200, no Cloudflare challenge. |
| Rate limits | The response carried `x-rate-limit-ip: 5:10:60,15:60:300,30:300:1800,600:21600:3600` (requests : window seconds : penalty seconds). Matches the proposal's 600 per 6 hours. |
| Static trade data | `GET /api/trade2/data/leagues` returns 200 from cache, no cookies. |
| Fetch and bulk exchange without sign-in | Not probed. EE2 calls them the same way as search, so likely fine; milestone 2 confirms. |
| Price service is "about 300 lines" | About 600 lines of Python in four modules, plus 1.9k lines of tests and fixtures. It reads `https://poe.ninja/poe2/api/economy`. |
| `hyprctl dispatch sendshortcut …` sends the copy keys | Unverified. This machine runs Hyprland 0.57.2 with the Lua config (`hl.bind`, `hl.dsp.*`); the dispatcher's name and arguments there need checking. |
| Clipboard handling | Kalandra polls every 48 ms for up to 500 ms and works around a Proton 10+ clipboard bug ([APT #1846](https://github.com/SnosMe/awakened-poe-trade/issues/1846)). |

### Upstream code measured

| Project | Commit | What | Size |
| --- | --- | --- | --- |
| EE2 | `a025aebe` (2026-12-17) | Parser, `renderer/src/parser` | 4.3k lines of TypeScript |
| EE2 | | Price-check logic without the Vue files | 8.1k lines |
| EE2 | | Parser tests and fixtures, `renderer/specs/Parser` | 4.1k lines, 13 test files |
| EE2 | | English data: `items.ndjson`, `stats.ndjson` | 4,574 and 3,109 records; 2.9 MB |
| Kalandra | `32381f70` (2026-12-25) | Estimator, `suggested-price.ts` | 180 lines |
| Kalandra | | Filter extras (waystones, value filters, jewels, mismatched damage) | about 360 lines, plus changes inside `create-stat-filters.ts` |
| Kalandra | | Price service | 600 lines of Python |

## Corrections to the proposal

1. **UI stack.** "winit + egui" becomes "egui on a smithay-client-toolkit layer surface". winit returns only for the
   Windows host.
2. **Sign-in is not an MVP item.** No embedded browser and no `POESESSID` handling until anonymous access stops
   working or the per-IP limits prove too tight.
3. **Hotkeys.** A normal Hyprland bind swallows the key in every application. The bind has to be non-consuming, or
   conditional on the focused window in the Lua config.
4. **Hiding the overlay.** EE2 hides the panel by watching global mouse and key events, which Wayland does not allow.
   The overlay can hide on: the hotkey again, Escape while it has keyboard focus, the game losing focus (Hyprland
   event socket), or an extra non-consuming bind.
5. **Sending the copy keys.** Three candidates, to be tried in this order: Hyprland's send-shortcut dispatcher, the
   virtual-keyboard Wayland protocol, XTest against XWayland (what EE2 does today).
6. **Memory.** 30–80 MB is optimistic with wgpu on Vulkan. Measure in milestone 0; fall back to the GL renderer
   (`egui_glow`) if it lands above about 100 MB.
7. **Hybrid graphics.** The laptop host runs EE2 through GPU offload. The overlay must pick its GPU deliberately
   (integrated by default) and that choice must be configurable.
8. **Estimator.** With AGPL-3.0 chosen, it is ported from Kalandra's code and tests, not re-implemented from the
   description.
9. **Price service.** The homelab runs services on NixOS without Docker, so the service becomes a Rust binary in this
   workspace run by a systemd timer, with its output served as static files.
10. **Data upkeep.** Syncing EE2's `items.ndjson` and `stats.ndjson` reduces per-patch work to: run the sync script,
    run the tests, fix what broke. EE2's public data builder may lag its author's private copy, so the built files
    are the thing to sync, not the builder.

## Risks

| # | Risk | Likelihood | Impact | Mitigation | Retired in |
| --- | --- | --- | --- | --- | --- |
| 1 | Copy keys cannot be sent to the game reliably on Hyprland | Medium | Blocks everything | Three candidate methods; EE2 proves XTest works | M0 |
| 2 | Layer-shell overlay misbehaves over the game (focus, input, fullscreen) | Medium | High | `OnDemand` keyboard focus; test windowed and fullscreen | M0 |
| 3 | Clipboard under Proton: text missing, late, or not restored | Medium | High | Data-control protocol; port Kalandra's workaround | M0 |
| 4 | Trade site starts challenging non-browser clients or requires sign-in | Low now | High | Honest User-Agent, strict rate limiting; fall back to a pasted `POESESSID`, then a sign-in webview | Ongoing |
| 5 | Parser port drifts from the game's item text | Medium | Medium | Port EE2's tests with the code; add every misparsed item as a fixture | M1, then ongoing |
| 6 | EE2 stops publishing data | Low | High over time | Kalandra's data as second source; own data builder as last resort | Ongoing |
| 7 | Scope: all four item kinds are in the MVP | High | Schedule | Order work so each kind ships end to end; rares first | M2–M4 |
| 8 | poe.ninja changes or restricts its PoE 2 API | Low | Medium | Price file is optional at run time; app works on listings alone | M3 |
| 9 | Windows backend lands late and the platform trait does not fit it | Medium | Medium | Keep the trait small; review it against Win32 before M4 ends | M6 |

## Effort

- MVP (milestones 0–4): about 14–20k lines of Rust including ported tests.
  - The proposal said 8–15k for a narrower MVP (no gems, waystones, tablets or price service).
- Largest pieces, by upstream size: trade filters and query building (8k), parser (4k), ported tests (4k).
- The ported test suites are the main lever on speed: they turn most of the core into mechanical, checkable porting.
- Ongoing: a data sync and fixture pass every patch and league.

## Sources

- Local clones of EE2 `a025aebe` and Kalandra `32381f70`.
- Live probes of `www.pathofexile.com/api/trade2` on 2026-12-25 (one search, one data request).
- [winit #2582](https://github.com/rust-windowing/winit/issues/2582),
  [GPUI layer-shell commit](https://git.secluded.site/zed/commit/b92664c52d7c49bb49acd06d2d40eb23b4e8c601),
  [wayapp](https://docs.rs/crate/wayapp/latest),
  [smithay-client-toolkit layer example](https://docs.rs/crate/smithay-client-toolkit/0.21.1/source/examples/simple_layer.rs),
  [GGG developer docs](https://www.pathofexile.com/developer/docs),
  [poe.ninja API page](https://poe.ninja/docs/api).
