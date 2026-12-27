Responses of www.pathofexile.com/api/trade2 recorded by hand with `oriath-gold check --json --record` on
2026-12-26 and 2026-12-27, one request at a time. Sellers' account names are replaced (`Seller01#0001`); whispers, stash names and
tokens are removed. Each file holds the request and the response (status, rate-limit headers, body).

| File | What |
| --- | --- |
| `leagues.json` | `data/leagues` |
| `search-rare-helmet.json` | Search by base only (Kamasan Tiara), Conquerors of Wraeclast |
| `fetch-rare-helmet-1.json`, `-2.json` | The first two pages of that search |
| `exchange-artificers-orb.json` | Exchange for Artificer's Orb, Conquerors of Wraeclast |
| `exchange-none.json` | Exchange with no offers (Standard): `"result": []` |
| `search-rare-helmet-filters.json` | The rare helmet's default preset (smart defaults on), 2026-12-27 |
| `search-magic-crossbow.json` | The magic crossbow's default preset, 2026-12-27 |
| `search-unique-belt.json` | The unique belt's default preset, 2026-12-27 |
| `search-corrupted-gem.json` | The skill gem, corrupted, default preset, 2026-12-27: `twice_corrupted` |
| `search-magic-tablet.json` | The magic tablet's exact preset, 2026-12-27 |
| `search-djinn-barya.json` | The Djinn Barya's exact preset, 2026-12-27: area level by ascendancy points |
| `search-rare-waystone.json` | The rare waystone's default preset (smart defaults on), 2026-12-27: `map.waystone` |
