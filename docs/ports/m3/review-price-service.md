# M3 review before: price service

Review before ([porting process](../../plan.md#porting-process), step 2) and scope inventory (step 3) for the M3 unit
"`og-prices`: port Kalandra's price service" and its category table. Input for the design (step 4). No Rust code.

- Upstream: Kalandra `32381f70` (AGPL-3.0). Paths under `priceService/` unless they start with `renderer/`.
- Scope: [port-scope](../../port-scope.md) rows "Price service: …" and "Price service categories"; owner answers 9
  and 10; decisions 6 and 14.
- The client (`renderer/src/web/background/Prices.ts`) is another reviewer's unit; §3.6 records only the file
  contract it imposes.
- Date: 2026-12-26.

## 1. Files read

| File | Lines | Read |
| --- | --- | --- |
| `price_service/ninja.py` | 178 | all |
| `price_service/transform.py` | 194 | all |
| `price_service/service.py` | 127 | all |
| `price_service/files.py` | 38 | all |
| `price_service/__main__.py`, `__init__.py` | 100 + 1 | all |
| `price_service/history.py` | 42 | all (deferred) |
| `tests/support.py` | 76 | all |
| `tests/test_ninja.py`, `test_transform.py`, `test_service.py` | 250 + 262 + 205 | all |
| `tests/test_files.py`, `test_main.py` | 53 + 173 | all |
| `tests/test_history.py` | 116 | test names (deferred) |
| `tests/fixtures/ninja/*.json` (5 files) | 26 + 115 + 115 + 179 + 87 | structure, `core`, first lines |
| `tests/fixtures/price_file.json`, `league_files.json` | 1 (1,707 B) + 7 | all |
| `README.md`, `Dockerfile`, `compose.yaml`, `nginx.conf` | 48 + 19 + 42 + 25 | all (context) |
| `docs/dev/modules/price-service.md` | 231 | all (upstream's own contract doc) |
| `renderer/public/data/namespaceMap.json` | 2,533 B, 23 entries | all |
| `renderer/specs/data/namespace-map.test.ts` | 44 | all |
| `renderer/src/web/background/Prices.ts` | 565 | 20–60 (line types), 180–215 (load), 438–505 (text search) |
| `renderer/src/web/background/price-source.ts` | 11 | all |

Upstream test count: 77 (`test_ninja` 17, `test_transform` 26, `test_service` 13, `test_files` 4, `test_main` 10,
`test_history` 7).

## 2. Review before

Verdicts: **carry**, **drop**, **change** (carry the behaviour, change the shape).

### Security (poe.ninja responses and the environment are untrusted)

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| S1 | No response size limit: `response.read()` reads the whole body, then `gzip.decompress` inflates it with no cap (gzip bomb). | `ninja.py:61-63` | change: cap the decompressed body while streaming (16 MiB; real sizes unknown, the fixtures are trimmed; measure on the first live run); over the cap = failed request. |
| S2 | `urllib.request.urlopen` follows redirects, to any host and to `http://`. | `ninja.py:58-60` | change: `redirect::Policy::none()`; a 3xx is a failed request. |
| S3 | League ids from poe.ninja go into the query string; encoded with `quote` (space → `%20`), but neither length nor content is bounded. | `ninja.py:121-124`, `129` | change: skip ids over 64 bytes or with control characters (logged, listed in `failed`); encode with `percent-encoding` (alphanumerics and `-._~` unescaped, as Python's `quote(safe="")`). `url`'s `query_pairs_mut` would send `+`, which upstream never sent. |
| S4 | File names from league ids: `[^a-z0-9]` stripped after `lower()`, so no `/`, `.` or dot-file can come out; empty and `index.json` refused; collisions refused. Sound. Python's and JS's `lower` are Unicode (U+212A KELVIN SIGN → `k`), so Rust must use `to_lowercase`, not `to_ascii_lowercase`, to match the client. | `transform.py:63-73`; `service.py:34-41`; `price-source.ts:5-7` | carry, with `str::to_lowercase`; a test for U+212A. |
| S5 | Values passed through unchecked: `detailsId`, `maxVolumeCurrency`, `maxVolumeRate`, a non-number `volumePrimaryValue`, and the whole `sparkline` object are copied verbatim. A nested object or a string holding `}}` in any of them breaks the client's text search (§3.6) for that line. | `transform.py:158-163`, `182-183`, `80-82` | change: typed lines (`detailsId: Option<String>`, `maxVolumeCurrency: Option<String>`, numbers as `Option<Number>`, sparkline `{totalChange: Number, data: [Number \| null]}`, else the empty sparkline); after serializing a line, check its first `}}` is its end, else skip it with a warning. |
| S6 | Rate names and `secondary` are untrusted strings inside `core`; a key or value holding `"}` ends the client's `parseXchg` early. Upstream only filters non-number rates. | `transform.py:129-131`, `124-125` | change: keep only rates whose name and `secondary` match `[a-z0-9-]{1,32}`; check the first `"}` after `{"rates":` ends `core`. |
| S7 | `parse_json` round-trips through `json.dumps` to reject `NaN`, `Infinity`, `1e999` and lone surrogates. | `ninja.py:85-90` | change: `serde_json` refuses all four while parsing; its recursion limit (128) covers `"[" * 100000`. Keep the test cases. |
| S8 | Non-finite results of the divine conversion (`1e308 * 10`) are caught by `allow_nan=False` at write time. `serde_json` writes a non-finite `f64` as `null` instead of failing. | `transform.py:114-115`, `137-138`, `193`; `service.py:83-85` | change: convert through `Number::from_f64`, which returns `None` for non-finite values; `None` = league error. |
| S9 | `write_atomic` opens `.<name>.tmp` with `open("wb")` (follows a planted symlink, truncates). The output dir is the service's own, so low risk. | `files.py:24-27` | change: remove a stale temp, then `create_new(true)`; same fsync file → rename → fsync dir order. |
| S10 | Temp files sit in the served folder; Kalandra's nginx returns 404 for dot-files. | `nginx.conf:16-18` | carry: the homelab ingress serves only `*.json` names without a leading dot (deploy task). |
| S11 | `Retry-After` in date form is ignored; seconds capped at a day. | `ninja.py:72-82` | change: see QS2 (date form honoured; cap kept). |
| S12 | Logs carry URLs and statuses only; no secret exists (no cookie, no key). The contact in the User-Agent comes from the environment. | `__main__.py:56`, `64` | change: fixed `og-prices/<version> (+https://github.com/rzuasti/oriath-gold-2)`, like the app's trade UA. |

### Efficiency

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| E1 | The ETag cache keeps every parsed response in memory across cycles; with run-once (decision 14) each URL is requested once per process, so it never hits. | `ninja.py:110`, `137-140`, `147-148`, `156` | drop (QS3). |
| E2 | `parse_json` serializes each response once more just to validate it. | `ninja.py:89` | drop (S7). |
| E3 | `exchange_lines` builds an id → item dict per response; fine. Each league keeps its 23 overviews' lines until written; fine. | `transform.py:147`; `service.py:47-57` | carry. |
| E4 | Python keeps int vs float text (`1132`, `2.0`) because it multiplies only when the factor is not 1. | `transform.py:114-115` | carry with `serde_json::Number` passthrough when the factor is exactly 1, so `price_file.json` is reproduced byte for byte. |

### Design and separation of concerns

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| D1 | The category list is read at run time from the app's `namespaceMap.json` (`schemaVersion`, `type`, `cx`); the client reads `ns` and `url` from the same file. | `transform.py:41-60`; `Prices.ts:470-505` | change: a Rust table (owner answer 10). Both sides need it: see QS1. |
| D2 | `league_file_name` is duplicated in Python and TS, kept equal by the shared fixture `league_files.json`. | `transform.py:63`; `price-source.ts:5` | change: one Rust function used by both `og-prices` and `og-core::prices` (QS1); the fixture becomes its test. |
| D3 | Transport is injected as `HttpGet` and sleep as a callable; tests replay replies. Good seam. | `ninja.py:52-53`, `96-110` | carry as a `Fetch` trait and a `Pause` trait. |
| D4 | `exchange_core` sees the whole response but `build_league` decides which category is the core by the string `"Currency"`. | `service.py:25`, `50-51` | change: a `core: bool` column in the table, a test that exactly one exchange row has it. |
| D5 | Errors are four exception classes plus `ValueError`/`ArithmeticError` caught broadly in `run_cycle`. | `ninja.py:30-39`; `transform.py:18`; `service.py:30`, `85` | change: `FetchError`, `LeagueError` (skips a league), `StopError` (ends the run) enums. |
| D6 | A stopped cycle (429, 3rd 5xx) leaves `index.json` from the previous cycle; leagues written before the stop are newer than the index says. | `service.py:78-93` | carry (index = last complete run); documented. |

### Simplicity

| # | Finding | Where | Verdict |
| --- | --- | --- | --- |
| P1 | Settings from 7 environment variables with validation; interval, namespace map path, contact and history dir have no use under a timer with a built-in table. | `__main__.py:22-66` | change: CLI flags `--output DIR` and `--state DIR` only; log level from `RUST_LOG`. |
| P2 | `PRICE_REQUEST_DELAY_SECONDS` and `timeout_seconds` are options nobody sets. | `__main__.py:63`; `ninja.py:102` | change: constants (1 s pause, 30 s timeout). |
| P3 | Windows branch for directory fsync. | `files.py:8-9`, `33` | drop. |
| P4 | Last-good-copy fallback and `If-None-Match`: dead under run-once (E1). | `ninja.py:94`, `139-140`, `160-162` | drop (QS3). |
| P5 | `as_object`/`as_array`/`_is_number` casts. | `transform.py:31-38`, `76-77` | change: `serde_json::Value` accessors and per-line `from_value`. |
| P6 | Sleep after the last request too (in `finally`). | `ninja.py:158-159` | change: pause between requests only; same pacing. |

### Scope

| # | Finding | Verdict |
| --- | --- | --- |
| C1 | `run_schedule`, the interval, Docker, compose, nginx, cloudflared. | drop (decision 14, port-scope) |
| C2 | `history.py`, `PRICE_HISTORY_DIR`, the history call in `run_cycle` (`service.py:90-91`) and its tests. | defer |
| C3 | Client, fetch, transform, cycle, atomic write, entry: in scope. | carry |
| C4 | Retry-After across runs: the schedule loop did the waiting (`service.py:115-127`); dropping it needs a replacement. | change (QS2) |

## 3. Behaviour to keep

### 3.1 Requests

1. `GET https://poe.ninja/poe2/api/economy/leagues`. Body: JSON array; take each entry's `id` when it is a string,
   skip the rest, keep the first 12 (`MAX_LEAGUES`, after skipping). Not a list = run fails, no files written.
2. For each league in that order, for each category in table order:
   - exchange (`cx: true`): `GET …/economy/exchange/current/overview?league=<id>&type=<Type>`
   - stash (`cx: false`): `GET …/economy/stash/current/item/overview?league=<id>&type=<Type>`
   - `league` before `type`; values percent-encoded (`Runes%20of%20Aldur`). Body must be a JSON object.
3. Headers: `User-Agent`, `Accept: application/json`, `Accept-Encoding: gzip`. (`If-None-Match` dropped, QS3.)
4. One request at a time; 1 s pause after each one (failed ones included). At most 1 + 12 × 23 = 277 requests;
   with today's 6 leagues, 139.
5. Timeout 30 s per request.

### 3.2 Failures (`ninja.py:136-178`, `service.py:78-93`)

| Case | Upstream | Keep |
| --- | --- | --- |
| 429 | stop the cycle at once (even with a cached copy); Retry-After seconds, ≤ 1 day | yes; persisted (QS2) |
| 5xx | counted; the 3rd in a row stops the cycle; any other status resets the count | yes, per run |
| other status, network error, cut body, bad gzip, invalid JSON, non-object body | failed request: fallback copy, else `NinjaError` | `FetchError`, no fallback |
| failed overview | league skipped, logged `league %r skipped: …`, listed in `failed`, old file kept | yes |
| failed league list | cycle ends, no `index.json` | yes; non-zero exit (QS5) |
| file name empty, `index.json`, or taken by an earlier league | league skipped before any request | yes |
| disk write fails | cycle ends (`run_schedule` logs it) | yes; non-zero exit |

### 3.3 Transform (`transform.py`)

- **Divine factor** of a response: `core.primary == "divine"` → 1; else `core.rates.divine` if a number > 0; else
  unknown. Unknown with lines → league error `core in <primary> has no divine rate to convert its lines`; unknown
  with no lines → empty category. Each response uses its own `core`.
- **Core** (from the `Currency` exchange response only; missing = league error): `rates` keeps number values only
  (others logged by name); if `primary != "divine"`: each rate except `divine` divided by the factor, then
  `rates[primary] = 1/factor`, `primary = "divine"`, `secondary = old primary`. Needs `rates` object and string
  `primary`/`secondary`, else league error. Order: `rates`, `primary`, `secondary`; rates keep upstream's insertion
  order (needed for byte equality: fixture has `exalted` before `chaos`).
- **Exchange lines**: `items` by string `id` (later duplicate wins); a line needs a string `id` matching an item with
  a string `name`, and a number `primaryValue` (not a bool); else skipped silently. Output keys in order: `name`,
  `primaryValue`×f, `detailsId` (from the item), `id`, `volumePrimaryValue`×f (if a number), `maxVolumeCurrency`,
  `maxVolumeRate`, `sparkline` (from `sparkline`).
- **Stash lines**: need string `name`, number `primaryValue`. Keys: `name`, `variant` (= `variant` if truthy, else
  `baseType`; omitted unless a string), `primaryValue`×f, `detailsId`, `sparkline` (from `sparkLine`, capital L).
- `items`/`lines` not a list (e.g. `null`) → empty, warning `<key> is <type>, not a list`. Missing sparkline →
  `{"totalChange":0,"data":[]}`.
- Categories: the 23 rows of `namespaceMap.json`, in order: exchange `Currency`, `Fragments`, `Abyss`, `UncutGems`,
  `LineageSupportGems` (ns GEM), `Essences`, `SoulCores`, `Idols`, `Runes`, `Ritual`, `Expedition`, `Delirium`,
  `Breach`, `Verisium`; stash `UniqueWeapons`, `UniqueArmours`, `UniqueAccessories`, `UniqueFlasks`, `UniqueCharms`,
  `UniqueJewels`, `UniqueTablets`, `UniqueSanctumRelics` (ns UNIQUE), `PrecursorTablets` (ns ITEM). Each row also has
  `url` (poe.ninja page slug, `^[a-z0-9]+(-[a-z0-9]+)*$`) used only by the client. Types unique.

### 3.4 Output files (`service.py:64-95`, `files.py`)

- `<slug>.json` per league, slug = `league_id.to_lowercase()` with every char outside `[a-z0-9]` removed. Fixture
  cases: `Runes of Aldur` → `runesofaldur.json`, `HC Runes of Aldur` → `hcrunesofaldur.json`, `../../etc/passwd` →
  `etcpasswd.json`.
- `index.json` (2-space indent, UTF-8, written last, only after a complete cycle):
  `{"generatedAt": "2026-10-18T12:00:00+00:00", "leagues": [{"id": str, "file": str}], "failed": [str]}`.
- Atomic write: `.<name>.tmp` in the same dir → write → fsync → rename → fsync dir; temp removed on failure; output
  dir created if missing.

### 3.5 Price file shape

One line, compact (`,` and `:` with no spaces), UTF-8 with non-ASCII kept, no trailing newline (the fixture adds
`\n`):

```text
{"core":{"rates":{<name>:number,…},"primary":"divine","secondary":str},
 "itemOverviews":[{"type":str,"lines":[<line>,…]},…]}            (one entry per category, table order)
exchange line: {"name":str,"primaryValue":num,"detailsId":str|null,"id":str,"volumePrimaryValue":num|null,
                "maxVolumeCurrency":str|null,"maxVolumeRate":num|null,"sparkline":{"totalChange":num,"data":[num|null]}}
stash line:    {"name":str,"variant":str (optional),"primaryValue":num,"detailsId":str|null,"sparkline":{…}}
```

All values in divines. Types in this sketch are the client's (`Prices.ts:25-49`); upstream writes whatever poe.ninja
sent for the unconverted fields (S5).

### 3.6 Contract imposed by the client's text search (`Prices.ts:438-505`)

- `parseXchg`: `JSON.parse` of the text from the first `{"rates":` to the first `"}` after it → `core` must be
  first, keys `rates`, `primary`, `secondary` in that order, and nothing in it may contain `"}` before `secondary`
  closes (S6).
- `splitJsonBlob`: splits at every `{"type":"`; the type is the text up to the next `"` → `type` is the first key of
  an overview, and no line may contain `{"type":"`.
- `findInDatabase`: searches `JSON.stringify({name, variant, primaryValue: 0})` minus `0}` → a line starts
  `{"name":…,"variant":…,"primaryValue":` (or without `variant`); string escaping must equal JS `JSON.stringify`
  (`serde_json` matches: `"`, `\`, control chars; non-ASCII and U+2028 raw). Reads to the first `}}` → `sparkline`
  last and the only nested object; no `}}` earlier in the line (S5).
- No spaces after `,` or `:` anywhere.

## 4. Upstream tests

Fixtures to copy: `tests/fixtures/ninja/*.json` (5), `price_file.json`, `league_files.json` (also used by the
client's port).

| File · test | What | Verdict |
| --- | --- | --- |
| ninja · `requests_the_exchange_and_stash_endpoints_with_an_encoded_league` | both URLs, `%20` | port |
| ninja · `identifies_itself_and_waits_after_every_request` | UA, gzip header, pause per request | port (pause between requests, P6) |
| ninja · `revalidates_with_the_etag_and_reuses_the_body_on_304` | ETag round trip | drop (QS3) |
| ninja · `falls_back_to_the_last_good_copy_when_a_request_fails` | fallback over 11 failure kinds | drop fallback (QS3); keep the failure list for the next test |
| ninja · `raises_when_a_request_fails_and_nothing_is_cached` | each failure kind + non-object body = error | port |
| ninja · `a_429_stops_the_cycle_even_with_a_last_good_copy` | 429 → stop, Retry-After 120 | port (no copy) |
| ninja · `the_third_server_error_in_a_row_stops_the_cycle` | 3rd 5xx stops | port |
| ninja · `any_other_status_starts_the_count_of_server_errors_again` | 200/304/404 reset | port (304 case dropped) |
| ninja · `reads_retry_after_in_seconds_up_to_a_day` | parse table | port; date case changes (QS2) |
| ninja · `returns_the_league_ids_in_order` | fixture order | port |
| ninja · `skips_entries_without_a_text_id` | malformed entries | port |
| ninja · `caps_the_count_after_skipping_malformed_entries` | 12 cap after skipping | port |
| ninja · `rejects_a_league_list_that_is_not_a_list` | object body = error | port |
| ninja · `decompresses_gzip_and_returns_the_etag` | local server, gzip | port (gzip only) |
| ninja · `returns_a_plain_body_unchanged` | local server | port |
| ninja · `returns_304_and_errors_as_replies` | 500, 429 + Retry-After | port (304 dropped) |
| ninja · `a_body_cut_short_or_corrupt_is_a_failed_request` | cut, cut gzip, corrupt gzip | port; add body-cap and redirect cases |
| transform · `reads_the_apps_namespace_map` | 23 rows, cx flags | port as table test |
| transform · `rejects_an_unknown_schema_version` | schemaVersion ≠ 1 | drop (no file to load) |
| transform · `rejects_a_map_that_is_not_a_list` | map shape | drop (same) |
| transform · `rejects_an_entry_without_a_text_type_or_cx` | entry shape | drop (same; types check it) |
| transform · `matches_the_cases_the_app_tests_read` | `league_files.json` | port |
| transform · `rejects_an_id_without_letters_or_digits` | `../ /` | port |
| transform · `rejects_an_id_that_gives_the_name_of_the_index` | `Index`, `IN-DEX` | port |
| transform · `joins_lines_with_item_names_in_the_parsed_key_order` | names, key order | port |
| transform · `reads_a_null_items_or_lines_as_empty` | `null` → empty + warning | port (warning not asserted) |
| transform · `skips_lines_without_an_item_or_a_numeric_value` | unknown id, bool value | port |
| transform · `skips_items_and_lines_without_a_string_id` | 4 id shapes | port |
| transform · `core_drops_the_item_list` | core keys | port |
| transform · `core_keeps_only_the_rates_that_are_numbers` | odd rates, `parseXchg` slice | port; add S6 cases |
| transform · `core_requires_rates_and_currencies` | 3 bad cores | port |
| transform · `core_in_exalted_becomes_rates_per_divine` | hardcore fixture | port (exact floats) |
| transform · `exchange_values_in_exalted_become_divines` | hardcore values | port |
| transform · `stash_values_follow_their_own_core` | chaos core | port |
| transform · `rejects_lines_it_cannot_convert` | 5 bad cores | port |
| transform · `needs_no_divine_rate_for_a_category_without_lines` | empty lines ok | port |
| transform · `uses_the_base_type_as_variant_and_drops_other_fields` | stash keys | port |
| transform · `prefers_the_variant_field_when_there_is_one` | tablets | port |
| transform · `skips_lines_without_a_text_name_or_a_numeric_value` | 5 bad lines | port |
| transform · `reads_null_lines_as_empty` | stash `null` | port |
| transform · `omits_a_missing_variant_and_fills_a_missing_sparkline` | defaults | port |
| transform · `writes_compact_json_and_keeps_non_ascii_names` | `Ölrune` | port |
| transform · `rejects_values_json_cannot_hold` | NaN | port (S8) |
| service · `matches_the_price_file_the_app_tests_read` | byte equality with `price_file.json` | port (key) |
| service · `names_a_currency_core_without_a_divine_rate` | error text | port |
| service · `needs_a_currency_category_for_the_exchange_rates` | no core | change: table test (D4) |
| service · `writes_a_file_per_league_and_an_index` | files, index | port (`Z` suffix, QS6) |
| service · `keeps_the_old_file_of_a_league_that_fails` | 503 + `///` | port |
| service · `a_429_stops_the_cycle_and_keeps_the_last_files` | 3 calls, files unchanged | port (304 routes → 200) |
| service · `skips_a_league_whose_file_name_is_the_index_or_an_earlier_leagues` | collisions, no requests | port |
| service · `keeps_the_old_file_of_a_league_with_a_category_it_cannot_convert` | chaos core | port |
| service · `skips_a_league_whose_values_the_file_cannot_hold` | NaN, surrogate, overflow, 10^400 | port (NaN/surrogate become parse errors) |
| service · `an_error_ends_only_its_cycle_and_the_next_starts_on_time`, `waits_the_rest_of_the_interval_or_not_at_all` | schedule | drop (C1) |
| service · `once_runs_one_cycle_and_logs_a_failed_request_without_a_traceback` | league list 503 | port as exit-status test |
| service · `a_stopped_cycle_waits_for_a_longer_retry_after` | wait = max(interval, Retry-After) | change: state-file test (QS2) |
| files · `replaces_the_target_and_leaves_no_temporary_file` | rename | port |
| files · `syncs_the_whole_text_before_the_rename_and_the_directory_after_it` | fsync order via fake disk | drop: needs an fsync seam for 2 calls; reviewed by reading |
| files · `syncs_only_the_file_where_the_platform_cannot_open_a_directory` | Windows | drop (P3) |
| files · `a_failed_write_keeps_the_target_and_leaves_no_temporary_file` | ENOSPC | port (read-only dir instead of a fake) |
| main · `uses_the_default_of_each_missing_variable`, `reads_each_variable`, `a_number_the_schedule_cannot_use_…`, `accepts_no_pause_between_requests`, `an_empty_history_folder_keeps_no_history`, `an_empty_contact_sends_the_default_contact` | env settings | drop (P1); clap parsing tested instead |
| main · `once_runs_one_cycle_and_returns` | 19 requests, 7 files, UA | port (end-to-end with fake fetch) |
| main · `keeps_a_copy_of_each_league_file_in_the_history_folder` | history | defer |
| main · `without_once_waits_the_interval_after_each_cycle` | loop | drop (C1) |
| main · `a_bad_setting_stops_the_service_before_any_request` | bad settings → no request, no dir | port the missing-flag case |
| history · all 7 (`keeps_a_compressed_copy…`, `a_later_cycle_keeps…`, `a_failed_league_gets_no_copy`, `low_disk_space…`, `a_failed_copy_is_logged…`, `an_unreadable_disk_size…`, `reads_the_free_space…`) | gzip history | defer (C2) |
| renderer `namespace-map.test.ts` (3) | ns set, url slug, unique types | port as table tests |

## 5. Proposed Rust shape

`crates/prices` (binary `og-prices`); every file headed
`// Ported from Kalandra priceService/price_service/<file> @ 32381f7 (AGPL-3.0).`

| Module | Holds |
| --- | --- |
| `main.rs` | clap `Args { output: PathBuf, state: PathBuf }`, `tracing-subscriber` with `RUST_LOG`, exit code |
| `ninja.rs` | `trait Fetch { fn get(&mut self, url: &str) -> Result<Reply, FetchError> }`, `Reply { status, body, retry_after }`; `HttpFetch` (reqwest blocking, rustls, gzip, no redirects, 30 s, 16 MiB cap); `NinjaClient<F, P: Pause>` with `leagues()`, `overview(league, &Category)`, the 5xx counter and `StopError` |
| `transform.rs` | pure: `divine_factor`, `core(&Value) -> Result<Core, LeagueError>`, `exchange_lines`, `stash_lines`, `price_file(&Core, &[Overview]) -> Result<String, LeagueError>` with the §3.6 self-checks |
| `cycle.rs` | `run(client, categories, output, now) -> Result<Index, StopError>`; `build_league`; file-name claims |
| `files.rs` | `write_atomic(dir, name, bytes) -> io::Result<()>` |
| `state.rs` | read/write the not-before time (QS2) |
| table + `league_file_name` | `og-core::prices` (QS1) |

Types: `Category { kind: &'static str, exchange: bool, core: bool, ns: Namespace, url: &'static str }`;
`Core { rates: Vec<(String, Number)>, primary: String, secondary: String }` (serialized as a map, keeping order);
`ExchangeLine`, `StashLine`, `Sparkline` with `#[derive(Serialize)]` in key order, numbers as `serde_json::Number`
(E4, S8); `Index { generated_at, leagues: Vec<IndexEntry>, failed: Vec<String> }`.

Errors (`thiserror`): `FetchError { Status(u16), Network(String), TooLarge, Json(serde_json::Error), Shape(&'static str) }`;
`StopError { RateLimited { retry_after: Option<Duration> }, ServerErrors { retry_after }, Leagues(FetchError), Write(io::Error) }`;
`LeagueError { FileName(..), Fetch { category, source }, NoDivineRate { category, primary }, NoCore, NotFinite, ContractBreak }`.

Dependencies (workspace has `reqwest`, `serde`, `serde_json`, `thiserror`, `tracing`, `tracing-subscriber`, `clap`,
`url`, `og-core`):

- `reqwest` with `blocking` added in `og-prices` (one sequential run; no runtime code). Alternative: `tokio` with
  `rt` + `macros`.
- New: `percent-encoding` (already transitive through `url`; S3), `httpdate` (Retry-After date form, QS2),
  `humantime` (RFC 3339 `generatedAt`), `tempfile` (dev only).

Tests, no network:

- Unit tests per module with a `FakeFetch` (URL fragment → queue of `Reply | FetchError`, records calls), as
  `support.py:31-44`, and a recording `Pause`.
- Fixtures in `crates/prices/tests/fixtures/` (JSON cannot carry the port header: a `PROVENANCE` file next to them).
- `HttpFetch` against a `std::net::TcpListener` thread on `127.0.0.1` (gzip, cut, corrupt, over cap, 3xx, 429 with
  `Retry-After`), as `test_ninja.py:175-246`.
- `build_league` output equals `price_file.json` minus its trailing newline (byte equality).
- One end-to-end test through `main`'s `run` with a temp dir: 6 leagues × 3 categories, 19 requests, 7 files.

## 6. Open questions

- **QS1 · Where the category table and `league_file_name` live.** Owner answer 10 says "a Rust table in
  `og-prices`", but the client port (`og-core::prices`) needs `ns`, `url` and the file name too, and `og-core` cannot
  depend on a binary. (a) table in `og-core::prices`, `og-prices` depends on `og-core`; (b) two copies kept equal by
  a test; (c) a small shared crate. **Recommend (a).**
- **QS2 · Retry-After across runs.** The dropped loop did the waiting. (a) write `not_before` (Unix seconds) to
  `--state` (systemd `StateDirectory`) on a 429 or a 3rd 5xx; a run before it logs and exits 0 without a request;
  (b) rely on the hourly timer (breaks the rule when Retry-After > 1 h); (c) sleep in-process. Date form: honour it
  via `httpdate`; no header → 1 h. **Recommend (a).**
- **QS3 · ETag cache and last-good-copy fallback.** Dead under run-once. (a) drop; a failed category fails its
  league, which keeps last hour's file; (b) persist bodies and ETags in `--state`. **Recommend (a).**
- **QS4 · A 404 on one category.** Upstream fails the whole league. (a) keep; (b) 404 = empty category with a
  warning. **Recommend (a)**, revisit if `index.json` shows a league failing every hour.
- **QS5 · Exit status.** Upstream `--once` always exits 0 (`service.py:115-125`). (a) 0 when `index.json` is
  written (failed leagues are warnings), 1 when the run stops or a write fails, 0 when skipped by `not_before`.
  **Recommend (a)**, so `systemctl --failed` shows real failures.
- **QS6 · `index.json`.** No app reads it. (a) keep, `generatedAt` as `…Z` (`humantime`); (b) drop. **Recommend
  (a)**: it is the freshness check for the homelab.
- **QS7 · Fixed values.** 1 s pause, 30 s timeout, 12 leagues, 16 MiB body, 64-byte league id: (a) constants;
  (b) flags. **Recommend (a).**
- **QS8 · Unchecked pass-through fields (S5, S6).** (a) typed, non-conforming → `null`/empty sparkline, lines that
  break the text search skipped; (b) copy as upstream. **Recommend (a)**; list it under differences from upstream.

## 7. Review after (2026-12-27)

- Not ported, with reasons: the local-server cases now test `og-core`'s `HttpTransport` (plain body, gzip, the
  limit counted after gzip, no redirect, corrupt gzip, https only) instead of the service; `writes_compact_json…`
  (no text-search contract, serde writes UTF-8 as is); `identifies_itself…` checks the User-Agent constant only,
  since `HttpTransport::with` sets it on every request.
- The 5xx count and its two tests were dropped: with one league and no retry, the first failure ends the run.
- The pause also follows the last request; harmless, kept for simplicity.

