# Runbook: patches, leagues and releases

Commands run in `nix develop`, from the repository root, unless a host is named.

| When | Do |
| --- | --- |
| The game was patched, or EE2 released new data | [Data refresh](#data-refresh), then [release](#release) |
| A new league starts | [New league](#new-league); usually a data refresh too |
| An item is misread or mispriced | [Fix an item](#fix-an-item) |

## Data refresh

The game data comes from EE2, so wait for the EE2 release that covers the patch. Until then new items and modifiers may
not be read; everything else keeps working.

1. Find EE2's latest release and its commit:

   ```bash
   tag=$(gh api repos/Kvan7/Exiled-Exchange-2/releases/latest --jq .tag_name)
   commit=$(gh api "repos/Kvan7/Exiled-Exchange-2/commits/$tag" --jq .sha)
   echo "$tag $commit"; grep commit: data/PROVENANCE
   ```

   Same commit: nothing to refresh.
2. Read what changed outside the data, for parser or filter fixes worth porting:
   `https://github.com/Kvan7/Exiled-Exchange-2/compare/<old>...<new>`. Port only what is in
   [scope](port-scope.md), following the [porting process](plan.md#porting-process).
3. Sync: `scripts/sync-data.sh "$commit"`. Never edit `data/` by hand.
4. Set the new commit as the default in `scripts/sync-data.sh` and as the EE2 pin in
   [architecture](architecture.md#provenance). The headers of ported files keep the commit they were ported from.
5. Run `scripts/check.sh` and fix what broke:
   - Dozens of failures at once: the data did not load. Look for the one line starting with `embedded data loads:` and
     ignore the `LazyLock instance has previously been poisoned` ones.
   - `every_category_is_known`: a new item category; add it to `ItemCategory`.
   - `hard_coded_stat_refs_exist`: a modifier the code names was reworded; use the new text.
   - A changed value in a fixture test: check it against the game before changing the expected value.
6. [Test in the game](#test-in-the-game), then [release](#release).

The app also refreshes the trade site's own item and stat lists, once a day. To get them at once, delete
`~/.cache/oriath-gold/trade-items.json` and `trade-stats.json` on the gaming host and restart the daemon.

## New league

The league's name must match the trade site's exactly. Read it from the league list on the trade site.

1. **Price service first.** On the homelab, set `services.og-prices.league` and deploy. poe.ninja needs some trades
   before it lists a league: until then a run fails and the next hourly one tries again.
2. **Check it:** `<price service>/index.json` names the new league, with a recent `generatedAt`.
3. **Then the app,** on every gaming host: `programs.oriath-gold.settings.league` in the dotfiles, or `league` in
   `~/.config/oriath-gold/config.toml` where that file is written by hand. Restart the daemon.
4. Price-check one unique: it shows a poe.ninja price, and Search finds listings.

| What you see | Cause |
| --- | --- |
| "league … is not on the trade site" | The name is wrong, or the league has not started |
| Listings, but no poe.ninja price and no estimate | No price file for this league yet; the log says `price file download failed` |
| Few listings, odd estimates | Normal in the first days: few sellers and fast-moving prices |

## Test in the game

1. `scripts/deploy.sh <host>` runs this working tree there. It stops the installed service.
2. Price-check one of each, a few seconds apart: rare, magic item, unique, currency stack, gem, waystone, tablet, and
   anything the patch added.
3. For each: the name and filters are right, and Search finds similar items.
4. Go back to the installed version: `systemctl --user stop oriath-gold-dev && systemctl --user start oriath-gold`.

## Fix an item

1. Get its text from the [check log](architecture.md#check-log) on the gaming host, or copy it in the game.
2. Save it in `crates/core/tests/fixtures/game/`, with the expected values in `crates/core/tests/fixtures/game.rs`.
   See the test fail.
3. Fix it, run `scripts/check.sh`, and test the item in the game.

A trade response needed for a test: `oriath-gold check --json --record <folder> <item file>`. This searches the live
site, so one at a time and by hand.

## Release

Built by whoever installs it, through the flake; there are no binaries to download until Windows (M6).

1. Everything is committed and `scripts/check.sh` passes.
2. Set `version` in `Cargo.toml`, then `cargo check` to update `Cargo.lock`.
   Patch number: fixes and data. Minor number: features, or a change to the config file.
3. Build both packages: `nix build --no-link .#default .#og-prices`.
4. Commit as `Release <version>`, tag and push:

   ```bash
   git tag -a v<version> -m "v<version>"
   git push origin main v<version>
   ```

5. Update the flake input and rebuild: the dotfiles for the app, the homelab for the price service (only when
   `crates/prices` or `og-core::prices` changed).

To go back, point the flake input at the previous tag: `github:rzuasti/oriath-gold-2/v<version>`.
