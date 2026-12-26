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
