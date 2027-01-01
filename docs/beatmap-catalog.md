# Shared local beatmaps

Use this database for installed difficulties in every desktop app. One local SQLite file, `beatmaps-v1.sqlite`, lives beside the shared game-folder registry. One row represents an exact .osu MD5. Copies in stable and lazer retain their separate installation IDs. Two edits with the same online ID can have different MD5s and stay distinct. A standalone app can browse maps without importing any scores.

## Choosing a collection source

Use `Profile::collections` for game collections. Use [`Profile::collection_copies`](../crates/score-engine/src/collection_copies/store.rs) for the latest saved Toolbox versions. For the shared picker, use [`copyKey(head)`](../packages/ui/src/music.ts) to pin the version. The engine resolves `copy:<id>:<version>` before applying filters in Score Explorer, Beatmap Explorer and Replay Viewer. Do not pass a bare Toolbox ID as a game collection. Repeated hashes count once for filtering.

For a repeatable read, keep both the copy ID and version, then call `Profile::collection_copy(id, version)`. Use [`Profile::collection_maps`](../crates/score-engine/src/collection_copies.rs) to resolve exact hashes against the current catalog. Join results back to the original sequence so repeated entries and missing difficulties survive. The [copy database](collection-manager.md) is user data. Never discard it when refreshing the catalog.

## Using it from another app

1. Run `pnpm capability beatmap` and use [the native profile](../crates/score-engine/src/catalog/query.rs) or [the shared desktop bridge](../packages/score-bridge/src/index.ts). Inject a narrow interface into a program. Keep the IPC adapter out of portable modules.
2. Toolbox checks approved installations in the background from Home. **Scan scores** also publishes the shared index. To index maps, songs and collections immediately without importing scores, choose **Refresh library** in [Beatmap Explorer](beatmap-explorer.md). Music reads the published index. After editing the folder list, run a scan to publish the new selection.
3. Pass an installation ID from the existing folder picker, a collection ID from `Profile::collections`, an exact revision or space-separated search terms. Omit filters for all revisions. Search includes artist, title, mapper, difficulty and supplied Latin metadata. Ask for 1–100 rows, default 40. Pages default to title then MD5 order. The optional `sort` field accepts `title`, `artist` or `difficulty` and `descending` reverses direction. Refresh older indexes to publish artist and difficulty labels for [Collection Manager](collection-manager.md). A missing first scan is distinct from zero matches.
4. Pass `revision` to the shared music player, or call `Profile::beatmap_bytes` in a native worker when a parser needs the file. The latter checks live roots and MD5 and tries alternate copies. Treat indexed media flags as hints. Never take a path from a webview.
5. For a new standalone host, register its release identifier in `shared_home`, keep preview identifiers isolated, and register the needed commands with the same managed profile as Toolbox. The standalone chart app currently has no local-map feature. Its online charts need no folder permission or scanner.

For a full-library visualization, reuse the [compact atlas API](../crates/score-engine/src/catalog/atlas.rs). `Profile::beatmap_atlas` returns a revision buffer and a snapshot token. Pass that token to `beatmap_matches`, `beatmap_rows` and `difficulty_set`. A zero-length row request revalidates the snapshot. Reload if the generation expired. Membership is per installation and verified set, independent of title and score history. Use `Profile::analyze_beatmaps` for explicit, cancellable local tag analysis. The [Explorer state](../modules/beatmap-explorer/src/catalog.svelte.ts) shows how to release data on navigation and share song playback.

To share a picker across beatmaps and recordings, use `LibrarySearch` and `collectionChoices` from `@osu-toolbox/ui`. In `catalog::Query`, `kind` selects either stable or lazer, `mode` selects the native ruleset (0–3), and `collection_revision` can pin the current version of `collection`. Pair `Profile::search_scoped_replays` with `ReplayScope { collection: Some((&list.id, &list.revision)), ..Default::default() }` to match imported scores and loose exports against the same list before paging. The native code maps a lazer SHA to its verified MD5. A stale list requires a new selection or refresh. [Replay Viewer](replay-viewer.md#previewing-installed-beatmaps) uses both interfaces.

For [base difficulty search](beatmap-explorer.md#search-base-difficulty), call `Profile::index_beatmap_details` explicitly on a blocking worker. It reuses validated entries for the current calculator and policy, checks approved files by exact revision and saves up to 16 results per batch. After 16 MiB of reads it finishes the current revision before checking cancellation. The job stops at a 32 GiB aggregate read limit. Missing and unsupported entries stay unknown and can consume budget again on retry. Search reads only the published snapshot. Pass parsed words and `AtlasFilter.comparisons` together, at most 31 terms in total. With comparisons present, mask bit 30 indicates missing values. Bit 31 always controls eligibility. Reapply the query after indexing because the atlas token and point positions stay unchanged.

Paged pickers pass up to 64 typed comparisons in `catalog::Query.comparisons`. The same base matcher checks the full ordered scope before applying the offset and limit. `Page.total` counts matching revisions and `Page.unknown` counts otherwise eligible revisions missing a requested value, including when no detail index exists. A plain text search bypasses the detail cache.

For an open detail view, use [`Profile::beatmap_details`](../crates/score-engine/src/catalog/details.rs) with its exact revision. The background lookup returns base settings, the tempo range from uninherited timing points, and pinned lazer stars and SS PP for the map's native mode with no mods. It verifies a live authorized copy on every lookup. The process retains a small cache of calculated values for revisits and does not scan the catalog or run the score calculator queue. A score's played rating and mods are separate from the base map values.

```rust
use score_engine::{Profile, catalog::Query};

fn page(profile: &Profile, mapper: &str) -> Result<score_engine::catalog::Page, score_engine::Error> {
    profile.beatmaps(&Query {
        search: mapper.to_owned(),
        limit: 20,
        ..Query::default()
    })
}
```

```ts
import { beatmaps } from '@osu-toolbox/score-bridge';

const matches = await beatmaps?.search({ search: 'Sotarks', limit: 20 });
```

## Ownership and freshness

| Consumer               | Shared work                                                                                                                              | Work kept separate                                                                                      |
| ---------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| Score Explorer         | Reads verified revision hints for a fresh incremental scan and publishes maps, song references and collection membership.                | Plays, duplicate links, aliases, private recoveries, calculator jobs, settings and resume checkpoints.  |
| Music and future tools | Bounded queries against a committed snapshot. An explicit refresh can populate the database without a score import.                      | Private recovered tracks stay in their owner's music view. File resolution still checks current access. |
| Mapset Verifier        | Directory inventories for stable, revision-keyed Realm previews for lazer, cached stable metadata and exact native no-mod lazer ratings. | Opening a set reads the selected saved files. Recheck runs current rules and safety checks each time.   |

Stable folder names and lazer set identities are separate from difficulty MD5s. Two folders with the same map can legitimately be different sets. Discovery is lazy, including when no score scan has run. Score-only folders need no Songs directory. The difficulty cache keys full map SHA-256, native mode, calculator revision and policy. Bump the policy or pinned revision with any change to calculation inputs. Modded, converted and score-specific performance stays separate.

## Consistency and recovery

- `Profile::open_suite` shares approved game folders and [one score history](shared-score-storage.md) across the desktop hosts. `Profile::open` stays isolated. The database contains internal native paths and is local user data. Never commit it or include it in logs.
- A publisher holds a cross-process writer lock. Readers use one WAL snapshot with matching grants. An explicit refresh may fail busy if another app is publishing. Retry once the other job finishes.
- The score store preserves resumable scans. A media-only host can use disposable staging with the same folder registry and published catalog. Matching inventory stamps avoid reparsing, and identical projections avoid a full shared rewrite.
- Cancellation, an incomplete directory traversal or a failed active media index must not replace a committed map snapshot. A malformed individual map can be skipped. A failed optional collection keeps the last committed membership for that installation. A mixed online/offline refresh indexes available roots and retains configured folders. Reconnect and refresh to restore offline locations. Removing or changing a grant makes the old shared selection ineligible immediately.
- The Rust review covered bounded inputs and path-free responses (`api-parse-dont-validate`), interrupted jobs and recoverable cache failures (`err-result-over-panic`), and measurements with real installations (`perf-profile-first`). The implementation extends existing SQLite, stable and Realm adapters without another parser or service.

A completed media inventory can publish even when score decoding fails. The score report's `skipped` flag describes score decoding alone. Use `Profile::published_music_revision` on the native shared directory to observe new music and game collections. The publication transaction records a digest of the song projection, source order, collection IDs, revisions and positions. Reading the token opens no score profile and reads no game files. An absent token is normal for older catalogs until the next publication. The stable collection stamp advances only after a successful publication, so a failed transaction can retry the same file.

The inventory checks audio availability even when all map stamps match. This adds bounded file probes on the delayed pass. An unchanged projection skips rewriting the song tables. See the [four-folder measurements](beatmap-benchmark.md) for earlier costs and record comparisons.

Run `cargo test --locked -p score-engine --test beatmap_catalog --test music --test installations --test profile`. Verifier comparisons require authorized real installations. Use scratch profiles, keep game files read-only, and compare committed identities as well as totals.

## Shared difficulty previews

All six map-enabled desktop hosts expose the same Rust detail lookups. The shared catalog populates `catalog_details` on demand after a verified local read. Each revision has a native mode, content digest, calculator revision and calculation policy. No per-host rebuild is required. New and revised maps calculate on first use. Publication upserts changed file records, retains unchanged details and prunes removed revisions after commit. Explicit inspection verifies live bytes and SHA-256. Playback independently resolves the exact map.

For scrolling only, `beatmap_card_details` checks folder grants, the canonical path and the scan stamp before using cached attributes. A same-length edit with a preserved modification time can remain visible until the next forced scan. Uncached reads share a 64 MiB budget per 16-item batch. Missing or over-budget previews can return empty. A failed optional cache write leaves calculated values usable. Cached base attributes are separate from modded and converted play statistics.
