# Replay cards and shared storage

## Method

Windows x64, Ryzen 7 5800XT, Rust 1.100.1, optimized build. Four fresh processes per version, alternating which ran first. The baseline used commit `16ba748` with the same [synthetic fixture](../crates/score-engine/examples/card_benchmark.rs) and one `beatmap_details` call per map. The branch used `beatmap_card_details` in groups of 16. The clock excludes fixture creation, compilation, IPC, artwork and browser rendering. A cold pass means an empty application cache. The OS file cache was left alone.

The temporary stable installation has 10,000 scores on one difficulty plus 256 different revisions with 16 objects each. Each timed page checks the results. The second profile shares the catalog and process. Traversing 256 revisions in order exceeds the native 128-entry memory cache. Search measures changing literal queries with no results across the score history only. It excludes loose exports. A separate regression test verifies a real result, aliases, legacy mods and changes committed by a second SQLite connection.

## Medians

| Workload                     | Samples per build | Before (ms) | After (ms) | Change |
| ---------------------------- | ----------------: | ----------: | ---------: | -----: |
| Initial scan                 |                 4 |      965.92 |    974.095 |  +0.8% |
| First 256 previews           |                 4 |     685.955 |    268.405 | -60.9% |
| Repeat 256 previews          |                12 |     675.435 |     173.17 | -74.4% |
| Second profile, 256 previews |                16 |      668.39 |     174.59 | -73.9% |
| 16 previews, repeated        |                20 |      40.665 |      11.34 | -72.1% |
| First history search         |                 4 |      209.36 |     212.67 |  +1.6% |
| Later history searches       |                24 |       81.05 |      4.135 | -94.9% |

## Storage

The standalone migration probe uses the same 10,000 synthetic file records in both layouts. It measures active SQLite pages above the empty schema, including indexes. Private staging used 9.68 MiB before and 7.39 MiB after, a 23.7% reduction. Free pages can be reused. Physical file length and WAL high-water marks can differ. The shared catalog grew by 96 KiB after caching 256 previews. These figures cannot predict the exact savings for a particular installation.

The suite still needs both a published snapshot and a resumable working copy. The migration removes repeated fields inside each private record. Sharing the entire row across both stores would require preserving a second host’s ability to publish a different inventory while a scan is interrupted. The [migration guide](shared-score-storage.md#history-schema-2) explains the compatibility impact.

## Reproduce

Run `pnpm benchmark cards` for three fresh runs of this checkout. Use `pnpm benchmark compare cards` to compare two local reports on the same machine. For the historical comparison, copy the example into the baseline checkout, replace the two batch calls with an ordered loop of per-map calls and omit the separate migration probe. Use `cargo build --release --locked -p score-engine --example card_benchmark` in each checkout and run each executable four times in alternating order. The browser tests separately hold artwork delivery open until map stats are visible, then check one additional batch for three results sharing a hash.
