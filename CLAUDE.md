# Oriath Gold 2

A native price-check overlay for Path of Exile 2, written in Rust. It replaces the Electron tools (Exiled Exchange 2,
Kalandra) on Hyprland first, Windows later. Personal tool, public source.

**Status and next steps:** [`docs/plan.md`](docs/plan.md). Read it before starting work, and tick items off as they
are done.

## Docs

- [`docs/plan.md`](docs/plan.md): milestones, tasks, exit criteria.
- [`docs/architecture.md`](docs/architecture.md): crates, data flow, platform layer, testing, provenance.
- [`docs/decisions.md`](docs/decisions.md): what was decided and why. Add a row when a decision changes.
- [`docs/runbook.md`](docs/runbook.md): what to do for a patch, a new league, a misread item or a release.
- [`docs/port-scope.md`](docs/port-scope.md): what is ported, dropped and deferred from EE2 and Kalandra.
- [`docs/assessment.md`](docs/assessment.md): feasibility review, verified facts, risks.
- [`docs/kalandra-assessment.md`](docs/kalandra-assessment.md): the original proposal.

## Layout

| Path | What |
| --- | --- |
| `crates/core` (`og-core`) | Parser, game data, filters, trade client, rate limiter, prices, estimator |
| `crates/platform` (`og-platform`) | Game window, copy keys, clipboard, overlay surface |
| `crates/ui` (`og-ui`) | egui views |
| `crates/app` (`oriath-gold`) | The binary: daemon, socket commands, headless commands |
| `crates/login` (`og-login`) | The trade site's login window, a process of its own |
| `crates/prices` (`og-prices`) | Price service that runs on the homelab |
| `data/` | Game data synced from EE2 by `scripts/sync-data.sh` |
| `scripts/` | `check.sh`, `deploy.sh`, `sync-data.sh` |

## Commands

Run inside `nix develop` (clippy and rustfmt are only in the dev shell).

| Command | Purpose |
| --- | --- |
| `cargo fmt --all` | Format |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Lint |
| `cargo test --workspace` | Test |
| `scripts/check.sh` | Format check, `cargo deny check`, lint and tests, in one go |
| `cargo run -p oriath-gold -- --help` | Run the app |
| `scripts/sync-data.sh [commit]` | Copy EE2's English data at the pinned (or given) commit into `data/` |
| `scripts/deploy.sh [host]` | Build this working tree, copy it to a host (default `umbu`) and restart its dev daemon |

## Rules

### Layering

- `og-core` has no platform, windowing or UI dependency and must run headless.
- `og-platform` has no pricing logic and knows nothing about items.
- `og-ui` does no I/O: views take state and return actions.
- Only `oriath-gold` wires them together.

### Porting and licenses

- The project is AGPL-3.0-only.
- Port the parser, filters, tests and data from **Exiled Exchange 2** (MIT).
- Port from **Kalandra** (AGPL) only what [`docs/port-scope.md`](docs/port-scope.md) lists (decisions 5 and 26).
- Start every ported file with `// Ported from <project> <path> @ <short commit> (<license>).`
- No line-by-line ports. Follow the [porting process](docs/plan.md#porting-process): review before, scope, design,
  port, review after.
- Port only what the agreed scope ([`docs/port-scope.md`](docs/port-scope.md)) lists. Ask the owner before porting
  anything outside it.
- Port the upstream tests together with the code they cover, for the behaviour in scope.
- List every deliberate difference from upstream in [`docs/architecture.md`](docs/architecture.md#provenance).
- Pinned upstream commits are listed in [`docs/architecture.md`](docs/architecture.md#provenance).

### Trade site and game

- Follow the `X-Rate-Limit-*` and `Retry-After` headers. Never hard-code limits or retry around them.
  One exception: our own request budget, which only makes us send less ([decision 38](docs/decisions.md)).
- **No test and no CI job may contact the trade site or poe.ninja.** Tests replay recorded responses.
- Live calls while developing: one at a time, by hand.
- Only the price service calls poe.ninja. The app never does.
- One clipboard copy per key press. Never read game memory. Never automate gameplay.

### Data

- `data/` is written by the sync script. Never edit it by hand.
- English only until after the MVP.

## Code style

- Format with `rustfmt`.
- Avoid import aliases (`use ... as ...`) unless necessary. `as _` for a trait used only for its methods is fine.
- Prefer plain arguments over a struct made only to satisfy `clippy::too_many_arguments`; allow the lint on that
  function instead.
- Keep code as simple, human-readable and modular as possible.
- Start every file with a short `//!` line saying what it holds (after the port header, if any).
- Errors: typed enums derived with `thiserror`. Logging: `tracing`.
- No `unsafe` outside `og-platform`; there, allow it per module with a reason.
- Add a dependency only when the code that needs it lands. Declare it in the workspace `Cargo.toml`, with a comment
  when the version or features are not obvious.

## Testing & linting

- Write or update tests for every new or modified component:
  - `og-core`, `og-prices`: unit and integration tests, from fixtures ported with the code.
  - `og-ui`: view and state tests.
  - `oriath-gold`: the headless commands.
- Exempt: the M0 prototype and the `og-platform` backends. They are tested by hand against the checklist in the plan;
  keep them thin.
- A misparsed or mispriced item becomes a test fixture before it is fixed.
- After any change, run all tests and do not continue until they pass.
- Run the linter after adding a significant chunk of code.
- Run `scripts/check.sh` before calling work done.

## Workflow

- Keep formatter changes: never revert a file just because the formatter reformatted it (even files you didn't
  otherwise touch), and add such changes to the current commit. Revert only if the reformatting actually introduces a
  bug.
- Milestone tasks live in `docs/plan.md`; tick them as they are done.
- Track follow-ups outside the plan (upstream PRs to check, things to revisit later) as GitHub issues with a due date
  in the body, never as memories: work spans multiple workstations.
- There is no CI for now: checks run locally. Add GitHub workflows only when a task needs them.
- Never add or commit `.env` files or any file containing secrets (the trade-site session cookie included).
