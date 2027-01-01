# PP Recommender

## Using the app

Open **PP Recommender** from Toolbox under Explore maps (`#pp-recommender`). On desktop choose **Try sample** to compare fictional Nori and Rei offline. The browser preview starts with Nori. Sample actions never launch osu!. On desktop leave the sample before using your own data.

1. Use **Refresh pool** to read the [shared beatmap index](beatmap-catalog.md) or import a trusted community snapshot in **Map pool**. A player lookup also checks the index when no library has been loaded. No folder scan or score import runs here.
2. Enter a name or numeric ID, choose a native game mode and press Enter. Toolbox requests up to 100 public bests through the [shared connection](shared-api.md). Results show the resolved player and mode. Use **Installation** to show all maps, installed maps in either client, stable or lazer copies, or **Not installed**. The last option shows community difficulties with no exact revision in either checked index. Import a pool for the current mode and refresh the library first. A different revision or another difficulty in the same set does not count as a match. Local charts can be unranked.
3. Compare tags directly in [B, the approved ranked view](pp-recommender-design/B.png). “(est.)” marks inferred patterns. Untagged means no label is available. Click anywhere on a card or table row to select the difficulty and focus its details. Compare columns in [A, the alternate table](pp-recommender-design/A.png).
4. Choose one scoring scenario for every row. The default is 98% full combo, zero misses, No Mod. Alternatives include 99% and 100% NM, 98% Hidden, and 98% NM with one miss and 80% combo rounded down. Mania ignores combo. Stable scoring applies even to lazer installations. The inspector shows the generated accuracy from discrete hits and estimated play PP before account weighting. These values cannot predict account gains. Unsupported estimates stay unavailable.
5. **Open in osu!** requests `osu://b/<difficulty-id>` through the system handler. The installation filter cannot choose the registered client. A sent request does not confirm playback. **Copy link** provides the web difficulty URL.

## Search and navigation

Installed recommendations follow [Japanese song titles](toolbox.md#japanese-song-titles). Imported and exported community pools use the original title. The display choice leaves rankings and scenario values unchanged.

The first ten positive PP bests set the target average. Ranking favors similar 98% NM estimates, No Mod bests within 0.3 stars of the rounded difficulty, and frequent appearances in a supplied cohort. Existing bests receive a penalty. Popularity can reflect exposure. The ranking is a heuristic and stays fixed across scenarios. No usable scores means you can still browse the pool.

Use Tab and Enter or Space to select a difficulty. Escape from details or actions returns to its row. Six results appear per page. Switching views keeps the current difficulty, filters and scenario. Reset filters and reset scenario operate separately. Home retains the session. Closing Toolbox discards the player, imported pool, selection and filters.

## Recovery

For an empty library, set up folders in Settings and refresh the library in [Beatmap Explorer](beatmap-explorer.md) first. The reader checks up to 96 indexed hashes in sorted order for the target mode plus the imported revisions. It checks up to 64 paths per revision with a 96 MiB total read budget. Missing, changed and unsupported charts drop out. An installed launch rechecks the chart identity and client with a 16 MiB budget. Refresh if files have moved.

Cancel or retry a failed lookup or refresh to retain the last completed results. A valid new mode starts a new selection. If player lookup succeeds but the index is unavailable, import a pool or retry after refreshing the library. A bad import leaves the previous pool intact. A conflicting imported ID never replaces verified local metadata. Reconnect through Global Settings for online errors. Use the exact link if the operating system has no handler.

## Making a community pool

There is no bundled player database or scheduled download. See the [source comparison and permission checks](pp-recommender-design/research.md) before choosing inputs. Use only authorized aggregates. Group best plays by native mode and exact chart revision. Count each player once per difficulty. Record the cohort size, input date, source rights, digests and calculator revision separately. Do not send raw scores, player identities or credentials to the builder.

Feed the [offline builder](../crates/score-engine/examples/pp_pool.rs) a UTF-8 JSON document of at most 64 MiB on standard input. Fields are `date` (UTC YYYY-MM-DD), `mode` (0–3), `players` (cohort size) and `charts` (1–256 unique difficulties). Each entry needs `id`, `revision` (lowercase MD5 of the exact UTF-8 chart bytes), `status` (ranked or approved), `support` (3 through cohort size) and `chart` (full .osu text including original line endings). The supplier must substantiate counts and eligibility. The calculator checks the identity, revision and mode.

```sh
cargo run --locked -p score-engine --example pp_pool < aggregate.json > candidate.json
```

Use a shell with byte-preserving redirection. On success compare counts and estimates with the prior export before choosing **Map pool → Import pool**. Rebuild from complete input when its date or calculator changes. Import checks the format version (`gemini-ba174151-stable-v1`), date, size (2 MiB), IDs and scenario shapes. It does not authenticate a supplier. Files cannot supply installed status, artwork URLs or launch commands. Reimport replaces the session snapshot. **Refresh pool** only updates local evidence.

## Ownership and checks

The [module](../modules/pp-recommender/src/Program.svelte) composes [shared controls](../DESIGN_SYSTEM.md). The [Toolbox bridge](../packages/score-bridge/src/managed/recommendations.rs) limits commands to the main window and handles cancellation, public Best and the numeric protocol link. The [score engine](../crates/score-engine/src/catalog/recommendations.rs) reads published revisions, reuses cached labels and the classifier, and calculates checked estimates for all four native modes. No app-specific index, auth store or game writes.

Run `pnpm exec playwright test tests/pp-recommender.spec.ts --workers=2` after the browser build, and `cargo test --locked -p score-engine --test pp_recommender` for [synthetic charts](../crates/score-engine/tests/pp_recommender.rs). The [browser spec](../tests/pp-recommender.spec.ts) exercises navigation, tags, client filters, scenario changes, import recovery and mock desktop commands. The browser suite covers the launcher round trip, whole-card and table selection, and recovery when a new pool cannot be checked. The Rust checks exercised stale client copies, exact siblings, ID validation and all five presets. The score-engine and score-bridge documentation checks passed separately after concurrent builds replaced shared artifacts. The approved views passed independent project and visual review after fixes to Escape focus, conflicting revisions and the default-client note. Synthetic checks covered all four modes, both Windows launcher palettes, narrow keyboard use, Nord, 125% CSS zoom and light and dark accessibility audits. An isolated Windows WebView2 session exercised the module with its desktop adapter, sample selection and safe native validation. Live lookup, production cohort licensing, registered game handlers, WKWebView and WebKitGTK remain outside this coverage. See [open work](../TODO.md#pp-recommender).
