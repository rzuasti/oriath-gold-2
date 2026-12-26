# Oriath Gold 2

A native price-check overlay for Path of Exile 2, written in Rust. It replaces the Electron tools (Exiled Exchange 2,
Kalandra) on Hyprland first, Windows later. Personal tool, public source.

**Status and next steps:** [`docs/plan.md`](docs/plan.md). Read it before starting work, and tick items off as they
are done.

## Docs

- [`docs/plan.md`](docs/plan.md): milestones, tasks, exit criteria.
- [`docs/architecture.md`](docs/architecture.md): crates, data flow, platform layer, testing, provenance.
- [`docs/decisions.md`](docs/decisions.md): what was decided and why. Add a row when a decision changes.
- [`docs/assessment.md`](docs/assessment.md): feasibility review, verified facts, risks.
- [`docs/kalandra-assessment.md`](docs/kalandra-assessment.md): the original proposal.

## Layout

| Path | What |
| --- | --- |
| `crates/core` (`og-core`) | Parser, game data, filters, trade client, rate limiter, prices, estimator |
| `crates/platform` (`og-platform`) | Game window, copy keys, clipboard, overlay surface |
| `crates/ui` (`og-ui`) | egui views |
| `crates/app` (`oriath-gold`) | The binary: daemon, socket commands, headless commands |
| `crates/prices` (`og-prices`) | Price service that runs on the homelab |
| `data/` | Game data synced from EE2 (created in milestone 1) |
| `scripts/` | `check.sh` and, later, the data sync |

## Commands

```bash
nix develop              # toolchain (clippy and rustfmt are only in the dev shell)
scripts/check.sh         # format check, clippy with warnings as errors, tests; what CI runs
cargo run -p oriath-gold -- --help
```

Run `scripts/check.sh` before calling work done.

## Rules

### Layering

- `og-core` has no platform, windowing or UI dependency and must run headless.
- `og-platform` has no pricing logic and knows nothing about items.
- `og-ui` does no I/O: views take state and return actions.
- Only `oriath-gold` wires them together.

### Porting and licenses

- The project is AGPL-3.0-only.
- Port the parser, filters, tests and data from **Exiled Exchange 2** (MIT).
- Port from **Kalandra** (AGPL) only the estimator, smart default filters and waystone search.
- Start every ported file with `// Ported from <project> <path> @ <short commit> (<license>).`
- Port the upstream tests together with the code they cover.
- Pinned upstream commits are listed in [`docs/architecture.md`](docs/architecture.md#provenance).

### Trade site and game

- Follow the `X-Rate-Limit-*` and `Retry-After` headers. Never hard-code limits or retry around them.
- **No test and no CI job may contact the trade site or poe.ninja.** Tests replay recorded responses.
- Live calls while developing: one at a time, by hand.
- Only the price service calls poe.ninja. The app never does.
- One clipboard copy per key press. Never read game memory. Never automate gameplay.

### Data

- `data/` is written by the sync script. Never edit it by hand.
- English only until after the MVP.

### Code

- No `unsafe` outside `og-platform`; there, allow it per module with a reason.
- Add a dependency only when the code that needs it lands.
- A misparsed or mispriced item becomes a test fixture before it is fixed.
