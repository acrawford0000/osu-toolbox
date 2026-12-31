# Beatmap Sync

## Using the app

Open **Beatmap Sync** from Home in the unified Tauri Toolbox. Compare one stable installation with one lazer installation offline. No account is required. This release makes a read-only plan. It never imports scores, copies beatmaps, changes game files or transfers collections.

1. In Global Settings, approve the game folders you want to compare. Choose one installation per client. Numbered aliases distinguish installations without exposing paths. A single eligible choice is selected automatically.
2. If needed, confirm **Refresh library**. This updates the [shared Toolbox index](beatmap-catalog.md) from approved folders and can remove obsolete entries from that index. Opening Beatmap Sync does not run a scan.
3. Select **Compare libraries**. Inspect a set and its difficulties. **Both directions** shows separate totals for each destination. A single direction hides additions going the other way. Held sets stay visible for review.
4. Optionally select **Check files**. It checks proposed additions in both directions, including filtered rows. Stable uses the approved Songs folders. Lazer uses the installation’s Realm manifest and file store. The check verifies chart revisions, checks referenced audio and counts logical source files and bytes, including shared files once per set. These numbers cannot predict compressed archive size, destination disk use or free space.

An exact match uses the indexed .osu revision. A positive difficulty ID with differing revisions signals a conflict. Multiple indexed copies of the same revision on one side signal a duplicate. Location counts describe the index. Use [Beatmap Auditor](beatmap-auditor.md) for physical verification. Cross-client grouping requires a shared revision or a shared positive difficulty ID. Two installations holding entirely disjoint difficulties can therefore show separate entries for the same online set. A title alone never identifies a set. A set with matching and absent siblings, conflicting revisions, duplicate copies or uncertain identity stays out of the totals. Only unambiguous whole sets missing on one side qualify.

## Search and navigation

[Inspector (B)](briefs/beatmap-sync-B.png) is the approved default. [Table (A)](briefs/beatmap-sync-A.png) expands evidence inline. Dalton approved both on 2026-12-31. The integrated header adds the view switch. Inspector uses a dialog on narrow windows. Switching views keeps the current results and inspected difficulty. Only the view preference persists under `beatmap-sync.view.v1`. With storage blocked it lasts for the session.

Press **/** to search. All words must match within the set, ignoring case. Search artist, title, mapper, difficulty, revision or a difficulty ID such as `#123`. Search and finding filters narrow the report without changing totals. Clear search preserves the finding. Use Enter or Space on the inspection control, then Escape to return. Home preserves the session, paging and selection while Toolbox stays open. Returning rechecks access and index freshness.

## Recovery

- An unindexed, partial, unavailable or overlapping source cannot establish absence. Review Global Settings and refresh. A complete empty installation is valid. If filters hide all results, clear the filters.
- Changing installations or publishing a new index invalidates the comparison. Refresh after editing stable files outside Toolbox. The report reflects indexed revisions, not a live filesystem watch.
- Cancel a comparison or file check to keep a still-valid report for the same pair. Use **Reload** after temporary access failures. If individual sets fail, the affected total stays unknown. Correct missing files or permissions, then **Retry failed**. For a changed source, refresh and compare again.

## Ownership and checks

The [module](../modules/beatmap-sync/src/Program.svelte) uses [shared controls](../packages/ui/src), the [desktop adapter](../packages/score-bridge/src/beatmap-sync.ts) and [managed commands](../packages/score-bridge/src/managed/beatmap_sync.rs). One native report is held in memory. Requests use installation IDs, a snapshot token and a run number. The [engine](../crates/score-engine/src/catalog/sync.rs) revalidates the catalog publication, grants, roots and lazer revision. It accepts no browser-supplied paths. File checks use [mapset readers](../crates/score-engine/src/mapsets.rs) and a [batched Realm snapshot](../crates/osu-lazer/src/realm/mapsets.rs).

Comparison applies the catalog map limit, 512 KiB per row and a 256 MiB input budget including a per-row allowance. Sets above 128 revisions are held without detailed evidence. Queries allow 32 words within 1,024 bytes and up to 32 sets per page within 4 MiB. File checks also apply per-set limits and aggregate file and chart budgets. Limit failures never count as zero-byte successes.

- Run `pnpm prepare:lazer`, then `cargo test --locked -p score-engine --test beatmap_sync -- --include-ignored` for [synthetic installations](../crates/score-engine/tests/beatmap_sync.rs). Expect separate client totals, stale report rejection and retry after restoring assets. Run `cargo test --locked -p score-engine --lib catalog::sync` for mixed, unrelated and oversized sets.
- After `pnpm build`, run `pnpm test tests/beatmap-sync.spec.ts --workers=2` for [synthetic bridge scenarios](../tests/beatmap-sync.spec.ts). Check view and Home continuity, cancellation, recovery and narrow keyboard navigation. Compare the two integrated layouts with the references above at 1440 × 900 in Explorer Dark.

### Read-only verification

The independent design review compared the integrated Inspector and Table with both approved renders. After adjusting result density, the 1440 × 900 Explorer Dark layout shows four sets and the pager. The synthetic browser tests cover both views, blocked preference storage, narrow and minimum windows, keyboard use, offline startup and a named theme. [Home tests](../tests/home.spec.ts) cover launcher navigation and decoding all nine palette previews. The [Windows launcher baselines](../tests/foundation.spec.ts-snapshots) reflect the updated app count and carousel position. Review them again when combining launcher registrations.

Windows WebView2 exercised Home, explicit refresh, comparison, file checks and switching views in an isolated profile, including a 125% CSS zoom check. Each synthetic client contributed one two-difficulty set with three files. Native tests also cover reconnected empty folders, missing audio, cancellation, changed revisions, retry and revocation. WKWebView, WebKitGTK, real user installations and transfers have not been tested.

### Upstream reference

The [MIT-licensed osu-sync reference](https://github.com/Finesssee/osu-sync/blob/98282627d8495d4703c6fefcf26b9b34dd732cf6/LICENSE) informed the workflow. We inspected [v0.2.1 release notes](https://github.com/Finesssee/osu-sync/releases/tag/v0.2.1) and [0.2.2 source at 9828262](https://github.com/Finesssee/osu-sync/tree/98282627d8495d4703c6fefcf26b9b34dd732cf6). Toolbox compares indexed difficulties within a set even when the destination contains its set ID. No app code was copied. To reassess, pin the new tag and commit, check its license and compare selection, sibling handling, cancellation and import behavior on equivalent synthetic fixtures. The [operation benchmarks](osu-sync-comparison.md) do not establish transfer performance. [Transfers, recovery and optional collections](../TODO.md#beatmap-sync) remain future work.
