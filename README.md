# Oriath Gold 2

A native price-check overlay for Path of Exile 2, written in Rust.

Press a hotkey over an item; the overlay reads the item text the game copies, searches the official trade site and
shows the listings with an estimated value.

**Status:** works on Hyprland; no release yet. See the [plan](docs/plan.md).

- Platforms: Hyprland (wlroots) first, Windows after the first usable version.
- A personal tool with public source. No support is promised.

## Development

```bash
nix develop
scripts/check.sh
```

Design and rules: [architecture](docs/architecture.md), [decisions](docs/decisions.md),
[runbook](docs/runbook.md), [assessment](docs/assessment.md).

## License and credits

Copyright (C) 2026 Ricardo Zuasti

Licensed under [AGPL-3.0-only](LICENSE).

Built on the work of:

- [Awakened PoE Trade](https://github.com/SnosMe/awakened-poe-trade) and
  [Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2), MIT. Their notice is in
  [`LICENSES/MIT.txt`](LICENSES/MIT.txt).
- [Kalandra](https://github.com/davidcristian/Kalandra), AGPL-3.0-only.

Not affiliated with or endorsed by Grinding Gear Games.
